use std::io::{self, BufRead};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Instant;

#[derive(Clone, Copy)]
enum Mode {
    Cli,
    Ffi,
}

struct Options {
    mode: Mode,
    model: String,
    output: String,
    prompt: String,
    backend: String,
    width: u32,
    height: u32,
    steps: u32,
    seed: i64,
    repeats: u32,
    exercise_crash: bool,
    cancel_after_ms: Option<u64>,
}

fn parse_options(args: impl IntoIterator<Item = String>) -> Result<Options, String> {
    let mut mode = None;
    let mut model = None;
    let mut output = None;
    let mut prompt = None;
    let mut backend = "metal".to_owned();
    let mut width = 512;
    let mut height = 512;
    let mut steps = 20;
    let mut seed = 42;
    let mut repeats = 1;
    let mut exercise_crash = false;
    let mut cancel_after_ms = None;
    let mut args = args.into_iter();

    while let Some(arg) = args.next() {
        let value = |args: &mut dyn Iterator<Item = String>, flag: &str| {
            args.next()
                .ok_or_else(|| format!("{flag} requires a value"))
        };
        match arg.as_str() {
            "--mode" => {
                mode = Some(match value(&mut args, "--mode")?.as_str() {
                    "cli" => Mode::Cli,
                    "ffi" => Mode::Ffi,
                    other => return Err(format!("unsupported mode: {other}")),
                });
            }
            "--model" => model = Some(value(&mut args, "--model")?),
            "--output" => output = Some(value(&mut args, "--output")?),
            "--prompt" => prompt = Some(value(&mut args, "--prompt")?),
            "--backend" => backend = value(&mut args, "--backend")?,
            "--width" => width = parse_number(&mut args, "--width")?,
            "--height" => height = parse_number(&mut args, "--height")?,
            "--steps" => steps = parse_number(&mut args, "--steps")?,
            "--seed" => seed = parse_number(&mut args, "--seed")?,
            "--repeats" => repeats = parse_number(&mut args, "--repeats")?,
            "--cancel-after-ms" => {
                cancel_after_ms = Some(parse_number(&mut args, "--cancel-after-ms")?)
            }
            "--exercise-crash" => exercise_crash = true,
            "--help" | "-h" => return Err(usage().to_owned()),
            other => return Err(format!("unknown argument: {other}\n{}", usage())),
        }
    }

    let options = Options {
        mode: mode.ok_or_else(|| format!("--mode is required\n{}", usage()))?,
        model: model.ok_or_else(|| format!("--model is required\n{}", usage()))?,
        output: output.ok_or_else(|| format!("--output is required\n{}", usage()))?,
        prompt: prompt.ok_or_else(|| format!("--prompt is required\n{}", usage()))?,
        backend,
        width,
        height,
        steps,
        seed,
        repeats,
        exercise_crash,
        cancel_after_ms,
    };
    if options.width == 0 || options.height == 0 || options.steps == 0 || options.repeats == 0 {
        return Err("width, height, steps, and repeats must be greater than zero".to_owned());
    }
    Ok(options)
}

fn parse_number<T: std::str::FromStr>(
    args: &mut impl Iterator<Item = String>,
    flag: &str,
) -> Result<T, String> {
    args.next()
        .ok_or_else(|| format!("{flag} requires a value"))?
        .parse()
        .map_err(|_| format!("{flag} has an invalid value"))
}

fn usage() -> &'static str {
    "Usage: dms-021 --mode cli|ffi --model PATH --output PATH --prompt TEXT [--backend NAME] [--width N] [--height N] [--steps N] [--seed N] [--repeats N] [--exercise-crash] [--cancel-after-ms N]"
}

fn worker_exit_message(success: bool, code: Option<i32>) -> String {
    if success {
        "worker completed".to_owned()
    } else if let Some(code) = code {
        format!("worker failed: exit code {code}")
    } else {
        "worker failed: terminated without an exit code".to_owned()
    }
}

fn worker_path(mode: Mode) -> io::Result<PathBuf> {
    let current = std::env::current_exe()?;
    let name = match (mode, cfg!(windows)) {
        (Mode::Cli, true) => "dms-021-worker-cli.exe",
        (Mode::Ffi, true) => "dms-021-worker-ffi.exe",
        (Mode::Cli, false) => "dms-021-worker-cli",
        (Mode::Ffi, false) => "dms-021-worker-ffi",
    };
    Ok(current.with_file_name(name))
}

fn exercise_crash_probe(mode: Mode) -> io::Result<()> {
    let mut child = Command::new(worker_path(mode)?)
        .arg("--crash-probe-wait")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("worker stdout was not captured"))?;
    let mut line = String::new();
    io::BufReader::new(stdout).read_line(&mut line)?;
    if line.trim() != "READY_FOR_KILL" {
        let status = child.wait()?;
        return Err(io::Error::other(format!(
            "worker did not enter crash probe mode ({}): {}",
            worker_exit_message(status.success(), status.code()),
            line.trim()
        )));
    }

    child.kill()?;
    let status = child.wait()?;
    if status.success() {
        return Err(io::Error::other(
            "crash probe unexpectedly exited successfully",
        ));
    }
    println!(
        "crash probe: parent survived; {}",
        worker_exit_message(status.success(), status.code())
    );
    Ok(())
}

fn worker_arguments(options: &Options) -> Vec<String> {
    let mut args = vec![
        "--model".to_owned(),
        options.model.clone(),
        "--output".to_owned(),
        options.output.clone(),
        "--prompt".to_owned(),
        options.prompt.clone(),
        "--backend".to_owned(),
        options.backend.clone(),
        "--width".to_owned(),
        options.width.to_string(),
        "--height".to_owned(),
        options.height.to_string(),
        "--steps".to_owned(),
        options.steps.to_string(),
        "--seed".to_owned(),
        options.seed.to_string(),
        "--repeats".to_owned(),
        options.repeats.to_string(),
    ];
    if let Some(timeout) = options.cancel_after_ms {
        args.extend(["--cancel-after-ms".to_owned(), timeout.to_string()]);
    }
    args
}

fn run(options: Options) -> Result<(), Box<dyn std::error::Error>> {
    println!(
        "stable-diffusion.cpp commit: {}",
        env!("DMS021_SDCpp_COMMIT")
    );
    if options.exercise_crash {
        exercise_crash_probe(options.mode)?;
    }

    let started = Instant::now();
    let output = Command::new(worker_path(options.mode)?)
        .args(worker_arguments(&options))
        .output()?;
    print!("{}", String::from_utf8_lossy(&output.stdout));
    eprint!("{}", String::from_utf8_lossy(&output.stderr));
    let message = worker_exit_message(output.status.success(), output.status.code());
    println!(
        "{message}; total wall time {:.3}s",
        started.elapsed().as_secs_f64()
    );
    if !output.status.success() {
        return Err(message.into());
    }
    Ok(())
}

fn main() {
    let result = parse_options(std::env::args().skip(1))
        .and_then(|options| run(options).map_err(|error| error.to_string()));
    if let Err(error) = result {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_options, worker_exit_message};

    #[test]
    fn reports_a_crashed_worker_without_misreporting_success() {
        assert_eq!(
            worker_exit_message(false, None),
            "worker failed: terminated without an exit code"
        );
    }

    #[test]
    fn reports_a_nonzero_worker_exit_code() {
        assert_eq!(
            worker_exit_message(false, Some(86)),
            "worker failed: exit code 86"
        );
    }

    #[test]
    fn reports_a_successful_worker() {
        assert_eq!(worker_exit_message(true, Some(0)), "worker completed");
    }

    #[test]
    fn rejects_zero_sized_generation_requests() {
        let args = [
            "--mode",
            "ffi",
            "--model",
            "model.safetensors",
            "--output",
            "out.ppm",
            "--prompt",
            "test",
            "--width",
            "0",
        ]
        .into_iter()
        .map(str::to_owned);
        assert!(matches!(
            parse_options(args),
            Err(message) if message == "width, height, steps, and repeats must be greater than zero"
        ));
    }
}
