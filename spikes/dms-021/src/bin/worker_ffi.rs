use dms_021_spike::validate_output;
use libloading::Library;
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

type Create =
    unsafe extern "C" fn(*const c_char, *const c_char, i32, *mut c_char, usize) -> *mut c_void;
type Generate = unsafe extern "C" fn(
    *mut c_void,
    *const c_char,
    *const c_char,
    i32,
    i32,
    i32,
    i64,
    *mut c_char,
    usize,
) -> i32;
type Cancel = unsafe extern "C" fn(*mut c_void);
type Destroy = unsafe extern "C" fn(*mut c_void);

struct Options {
    model: String,
    output: String,
    prompt: String,
    backend: String,
    width: i32,
    height: i32,
    steps: i32,
    seed: i64,
    repeats: u32,
    cancel_after_ms: Option<u64>,
}

fn parse_options(args: impl IntoIterator<Item = String>) -> Result<Options, String> {
    let mut model = None;
    let mut output = None;
    let mut prompt = None;
    let mut backend = "metal".to_owned();
    let mut width = 512;
    let mut height = 512;
    let mut steps = 20;
    let mut seed = 42;
    let mut repeats = 1;
    let mut cancel_after_ms = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--crash-probe-wait" => {
                println!("READY_FOR_KILL");
                loop {
                    std::thread::park();
                }
            }
            "--model" => model = Some(next(&mut args, "--model")?),
            "--output" => output = Some(next(&mut args, "--output")?),
            "--prompt" => prompt = Some(next(&mut args, "--prompt")?),
            "--backend" => backend = next(&mut args, "--backend")?,
            "--width" => width = number(&mut args, "--width")?,
            "--height" => height = number(&mut args, "--height")?,
            "--steps" => steps = number(&mut args, "--steps")?,
            "--seed" => seed = number(&mut args, "--seed")?,
            "--repeats" => repeats = number(&mut args, "--repeats")?,
            "--cancel-after-ms" => cancel_after_ms = Some(number(&mut args, "--cancel-after-ms")?),
            other => return Err(format!("unknown worker argument: {other}")),
        }
    }
    let options = Options {
        model: model.ok_or("--model is required")?,
        output: output.ok_or("--output is required")?,
        prompt: prompt.ok_or("--prompt is required")?,
        backend,
        width,
        height,
        steps,
        seed,
        repeats,
        cancel_after_ms,
    };
    if options.width <= 0 || options.height <= 0 || options.steps <= 0 || options.repeats == 0 {
        return Err("width, height, steps, and repeats must be greater than zero".to_owned());
    }
    Ok(options)
}

fn next(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next()
        .ok_or_else(|| format!("{flag} requires a value"))
}

fn number<T: std::str::FromStr>(
    args: &mut impl Iterator<Item = String>,
    flag: &str,
) -> Result<T, String> {
    next(args, flag)?
        .parse()
        .map_err(|_| format!("{flag} has an invalid value"))
}

fn output_for_repeat(path: &str, index: u32) -> String {
    if index == 0 {
        return path.to_owned();
    }
    let path = Path::new(path);
    let stem = path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("image");
    path.with_file_name(format!("{stem}-{}.ppm", index + 1))
        .to_string_lossy()
        .into_owned()
}

fn seed_for_repeat(seed: i64, _: u32) -> i64 {
    seed
}

fn error_text(buffer: &[c_char]) -> String {
    unsafe { CStr::from_ptr(buffer.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let options = parse_options(std::env::args().skip(1))?;
    let bridge_path =
        std::env::var_os("DMS_SD_BRIDGE").ok_or("set DMS_SD_BRIDGE to the built bridge library")?;
    let library = unsafe { Library::new(bridge_path)? };
    let create: Create = unsafe { *library.get(b"dms_sd_create\0")? };
    let generate: Generate = unsafe { *library.get(b"dms_sd_generate\0")? };
    let cancel: Cancel = unsafe { *library.get(b"dms_sd_cancel\0")? };
    let destroy: Destroy = unsafe { *library.get(b"dms_sd_destroy\0")? };

    let model = CString::new(options.model)?;
    let backend = CString::new(options.backend)?;
    let mut error = vec![0 as c_char; 2048];
    let load_started = Instant::now();
    let context = unsafe {
        create(
            model.as_ptr(),
            backend.as_ptr(),
            0,
            error.as_mut_ptr(),
            error.len(),
        )
    };
    if context.is_null() {
        return Err(format!("model load failed: {}", error_text(&error)).into());
    }
    println!(
        "ffi model-load wall={:.3}s",
        load_started.elapsed().as_secs_f64()
    );

    let context_address = context as usize;
    let cancel_fn = cancel;
    let (cancel_sender, cancel_receiver) = mpsc::channel();
    let cancel_thread = options.cancel_after_ms.map(|timeout| {
        std::thread::spawn(move || {
            if matches!(
                cancel_receiver.recv_timeout(Duration::from_millis(timeout)),
                Err(RecvTimeoutError::Timeout)
            ) {
                unsafe { cancel_fn(context_address as *mut c_void) };
                eprintln!("ffi cancel requested after {timeout}ms");
            }
        })
    });
    let context_address = context as usize;
    let cancel_fn = cancel;
    let handler = ctrlc::set_handler(move || unsafe {
        cancel_fn(context_address as *mut c_void);
        eprintln!("ffi cancel requested by interrupt");
    });
    if let Err(error) = handler {
        unsafe { destroy(context) };
        return Err(error.into());
    }

    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        for index in 0..options.repeats {
            let prompt = CString::new(options.prompt.as_str())?;
            let output_name = output_for_repeat(&options.output, index);
            let output_path = CString::new(output_name.as_str())?;
            error.fill(0);
            let started = Instant::now();
            let status = unsafe {
                generate(
                    context,
                    prompt.as_ptr(),
                    output_path.as_ptr(),
                    options.width,
                    options.height,
                    options.steps,
                    seed_for_repeat(options.seed, index),
                    error.as_mut_ptr(),
                    error.len(),
                )
            };
            println!(
                "ffi run {}: status={} wall={:.3}s output={}",
                index + 1,
                status,
                started.elapsed().as_secs_f64(),
                output_path.to_string_lossy()
            );
            if status != 0 {
                return Err(format!("generation failed: {}", error_text(&error)).into());
            }
            validate_output(
                Path::new(&output_name),
                u32::try_from(options.width)?,
                u32::try_from(options.height)?,
            )?;
            println!("image-content validation passed: {output_name}");
        }
        Ok(())
    })();

    let _ = cancel_sender.send(());
    if let Some(handle) = cancel_thread {
        handle
            .join()
            .map_err(|_| "cancellation timer thread panicked")?;
    }
    unsafe { destroy(context) };
    result
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::seed_for_repeat;

    #[test]
    fn repeated_runs_keep_the_comparison_seed_fixed() {
        assert_eq!(seed_for_repeat(42, 0), 42);
        assert_eq!(seed_for_repeat(42, 1), 42);
    }
}
