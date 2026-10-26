use dms_021_spike::validate_output;
use std::io::{self, Read};
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

struct Options {
    model: String,
    output: String,
    prompt: String,
    backend: String,
    width: u32,
    height: u32,
    steps: u32,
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
                    thread::park();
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
    if options.width == 0 || options.height == 0 || options.steps == 0 || options.repeats == 0 {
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
    let extension = path
        .extension()
        .and_then(|name| name.to_str())
        .unwrap_or("png");
    path.with_file_name(format!("{stem}-{}.{}", index + 1, extension))
        .to_string_lossy()
        .into_owned()
}

fn run_sd_cli(
    options: &Options,
    output_path: &str,
) -> io::Result<(ExitStatus, String, String, bool)> {
    let executable = std::env::var_os("DMS_SD_CLI")
        .ok_or_else(|| io::Error::other("set DMS_SD_CLI to the pinned sd-cli executable"))?;
    let mut child = Command::new(executable)
        .args([
            "--model",
            &options.model,
            "--prompt",
            &options.prompt,
            "--backend",
            &options.backend,
            "--batched-cfg",
            "off",
            "--width",
            &options.width.to_string(),
            "--height",
            &options.height.to_string(),
            "--steps",
            &options.steps.to_string(),
            "--seed",
            &options.seed.to_string(),
            "--output",
            output_path,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let mut stdout = child.stdout.take().expect("stdout was piped");
    let stdout_reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = stdout.read_to_end(&mut bytes);
        (result, bytes)
    });
    let mut stderr = child.stderr.take().expect("stderr was piped");
    let stderr_reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = stderr.read_to_end(&mut bytes);
        (result, bytes)
    });

    let started = Instant::now();
    let mut cancelled = false;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if let Some(timeout) = options.cancel_after_ms
            && started.elapsed() >= Duration::from_millis(timeout)
        {
            child.kill()?;
            cancelled = true;
            break child.wait()?;
        }
        thread::sleep(Duration::from_millis(20));
    };
    let (stdout_result, stdout) = stdout_reader
        .join()
        .map_err(|_| io::Error::other("sd-cli stdout reader panicked"))?;
    stdout_result?;
    let (stderr_result, stderr) = stderr_reader
        .join()
        .map_err(|_| io::Error::other("sd-cli stderr reader panicked"))?;
    stderr_result?;
    Ok((
        status,
        String::from_utf8_lossy(&stdout).into_owned(),
        String::from_utf8_lossy(&stderr).into_owned(),
        cancelled,
    ))
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let options = parse_options(std::env::args().skip(1))?;
    for index in 0..options.repeats {
        let output_path = output_for_repeat(&options.output, index);
        let started = Instant::now();
        let (status, stdout, stderr, cancelled) = run_sd_cli(&options, &output_path)?;
        print!("{stdout}");
        eprint!("{stderr}");
        println!(
            "cli run {}: status={:?} cancelled={} wall={:.3}s output={}",
            index + 1,
            status.code(),
            cancelled,
            started.elapsed().as_secs_f64(),
            output_path
        );
        if !status.success() {
            return Err(format!("sd-cli exited with {}", status).into());
        }
        validate_output(Path::new(&output_path), options.width, options.height)?;
        println!("image-content validation passed: {output_path}");
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
