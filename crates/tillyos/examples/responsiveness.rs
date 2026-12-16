//! Run the same short foreground operation before, during and after an
//! optional workload. Keep this example outside the installed packages.
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, Read, Write},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tillyos::fsutil::TempDir;

fn read(path: &str) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_owned())
}

fn counter(text: &str, key: &str) -> Option<u64> {
    text.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        (words.next()? == key).then(|| words.next()?.parse().ok())?
    })
}

fn property(unit: Option<&str>, name: &str) -> Option<u64> {
    let mut cmd = Command::new("systemctl");
    if unit.is_some() {
        cmd.arg("--user");
    }
    cmd.args(["show", "--value", "-p", name]);
    if let Some(u) = unit.filter(|s| !s.is_empty()) {
        cmd.arg(u);
    }
    let out = cmd.output().ok()?;
    String::from_utf8(out.stdout)
        .ok()?
        .trim()
        .parse()
        .ok()
        .filter(|x: &u64| *x > 0)
}

fn pressure(text: &str, kind: &str) -> Option<u64> {
    text.lines()
        .find(|l| l.split_whitespace().next() == Some(kind))?
        .split_whitespace()
        .find_map(|s| s.strip_prefix("total=")?.parse().ok())
}

fn zram(text: &str) -> Value {
    let mut fields = text.split_whitespace().map(|s| s.parse::<u64>());
    let (Some(Ok(original)), Some(Ok(compressed)), Some(Ok(allocated))) =
        (fields.next(), fields.next(), fields.next())
    else {
        return Value::Null;
    };
    let ratio = |n: u64| (n > 0).then(|| original as f64 / n as f64);
    json!({"original":original,"compressed":compressed,"allocated":allocated,"ratio":ratio(compressed),"effective_ratio":ratio(allocated)})
}

fn snapshot() -> Value {
    let mem = read("/proc/meminfo").unwrap_or_default();
    let vm = read("/proc/vmstat").unwrap_or_default();
    let mut result = json!({
        "zram_bytes": zram(&read("/sys/block/zram0/mm_stat").unwrap_or_default()),
        "mmcblk0_stat": read("/sys/block/mmcblk0/stat"),
        "cpu_ticks": read("/proc/stat").and_then(|s| s.lines().next().map(str::to_owned))
    });
    for key in [
        "MemTotal",
        "MemAvailable",
        "Cached",
        "Dirty",
        "Writeback",
        "SwapFree",
        "AnonPages",
        "SReclaimable",
    ] {
        result["kib"][key] = json!(counter(&mem, &format!("{key}:")));
    }
    for key in [
        "pswpin",
        "pswpout",
        "compact_stall",
        "pgmajfault",
        "workingset_refault_file",
        "pgscan_direct",
        "oom_kill",
    ] {
        result["vm"][key] = json!(counter(&vm, key));
    }
    for resource in ["cpu", "memory", "io"] {
        let psi = read(&format!("/proc/pressure/{resource}")).unwrap_or_default();
        for kind in ["some", "full"] {
            result["stall_us"][resource][kind] = json!(pressure(&psi, kind));
        }
    }
    result
}

fn summary(mut times: Vec<u128>) -> Value {
    times.sort_unstable();
    let percentile = |p: usize| {
        times
            .get((times.len() * p).div_ceil(100).saturating_sub(1))
            .copied()
    };
    json!({"n":times.len(),"median_us":percentile(50usize),"p95_us":percentile(95usize),"max_us":times.last()})
}

fn run(args: &[String], output: Stdio) -> io::Result<()> {
    let status = Command::new(&args[0])
        .args(&args[1..])
        .stdout(output)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("command failed: {status}")))
    }
}

fn phase(name: &str, args: &[String], count: usize, running: impl Fn() -> bool) -> io::Result<()> {
    let before = snapshot();
    let start = Instant::now();
    let mut times = Vec::new();
    for i in 0..count {
        if i > 0 {
            thread::sleep(Duration::from_millis(250));
        }
        if !running() {
            break;
        }
        let now = Instant::now();
        run(args, Stdio::null())?;
        times.push(now.elapsed().as_micros());
    }
    let elapsed = start.elapsed().as_micros();
    println!(
        "{}",
        json!({"phase":name,"elapsed_us":elapsed,"latency":summary(times.clone()),"samples_us":times,"before":before,"after":snapshot()})
    );
    Ok(())
}

// Use a new file on the requested filesystem. Each sample includes the
// durability barrier; never flush unrelated files or evict the page cache.
fn storage(dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDir::new_in(dir, ".tillyos-latency-")?;
    let mut file = fs::File::create_new(temp.path().join("sample"))?;
    let mut data = vec![0; 65536];
    io::Read::read_exact(&mut fs::File::open("/dev/urandom")?, &mut data)?;
    let mut samples = Vec::new();
    for _ in 0..32 {
        let start = Instant::now();
        file.write_all(&data)?;
        file.sync_data()?;
        samples.push(start.elapsed().as_micros());
        thread::sleep(Duration::from_millis(100));
    }
    println!("{}", json!({"write_sync_64k":summary(samples)}));
    Ok(())
}

// Minimal Debian installations can have less than a MiB of metadata.
fn page_sample(source: impl Read) -> io::Result<Vec<u8>> {
    const SIZE: usize = 1024 * 1024;
    let mut block = Vec::with_capacity(SIZE);
    source.take(SIZE as u64).read_to_end(&mut block)?;
    if block.is_empty() {
        return Err(io::Error::other("empty dpkg status"));
    }
    while block.len() < SIZE {
        block.extend_from_within(..block.len().min(SIZE - block.len()));
    }
    Ok(block)
}

// Use identical anonymous pages with and without a transient MemoryHigh.
// The CPU delta includes reclaim and faults as well as compression.
fn memory() -> io::Result<()> {
    let group = read("/proc/self/cgroup")
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("0::/").map(str::to_owned))
        })
        .ok_or_else(|| io::Error::other("requires cgroup v2"))?;
    let dir = Path::new("/sys/fs/cgroup").join(group);
    let cpu = || {
        fs::read_to_string(dir.join("cpu.stat"))
            .ok()
            .and_then(|s| counter(&s, "system_usec"))
    };
    let available = counter(&fs::read_to_string("/proc/meminfo")?, "MemAvailable:");
    if available.is_none_or(|kib| kib < 512 * 1024) {
        return Err(io::Error::other("less than 512 MiB available"));
    }
    let block = page_sample(fs::File::open("/var/lib/dpkg/status")?)?;
    let before = cpu();
    let mut data = Vec::with_capacity(48 * block.len());
    for _ in 0..48 {
        data.extend_from_slice(&block);
        thread::sleep(Duration::from_millis(60));
    }
    let peak = snapshot();
    let swapped = fs::read_to_string(dir.join("memory.swap.current"))?;
    let start = Instant::now();
    for chunk in data.chunks(4096) {
        std::hint::black_box(chunk[0]);
    }
    let elapsed = start.elapsed().as_micros();
    let system = cpu().zip(before).and_then(|(a, b)| a.checked_sub(b));
    println!(
        "{}",
        json!({"resident_sample":peak,"scope_swap_bytes":swapped.trim().parse::<u64>().ok(),
        "scope_system_us":system,"reread_us":elapsed})
    );
    Ok(())
}

fn memory_scope(high: &str) -> io::Result<()> {
    if !matches!(high, "32" | "96") {
        return Err(io::Error::other("use 32 or 96 MiB for MemoryHigh"));
    }
    let status = Command::new("systemd-run")
        .args([
            "--quiet",
            "--user",
            "--scope",
            "-p",
            &format!("MemoryHigh={high}M"),
            "-p",
            "MemoryMax=128M",
        ])
        .arg(env::current_exe()?)
        .arg("--memory")
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!("memory scope failed: {status}")));
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args == ["--memory"] {
        return Ok(memory()?);
    }
    let (foreground, load) = match args.iter().position(|s| s == "--during") {
        Some(i) if i + 1 < args.len() => (&args[..i], &args[i + 1..]),
        None => (args.as_slice(), &[][..]),
        _ => return Err("missing workload".into()),
    };
    if foreground.is_empty() {
        return Err("usage: responsiveness PROBE [ARGS...] [--during WORKLOAD ...]".into());
    }
    let login = property(
        Some("graphical-session.target"),
        "ActiveEnterTimestampMonotonic",
    )
    .zip(property(Some(""), "UserspaceTimestampMonotonic"))
    .and_then(|(a, b)| a.checked_sub(b));
    println!(
        "{}",
        json!({
            "kernel":read("/proc/sys/kernel/osrelease"),
            "desktop":env::var("XDG_CURRENT_DESKTOP").ok(),
            "userspace_start_us":property(None,"UserspaceTimestampMonotonic"),
            "boot_finished_us":property(None,"FinishTimestampMonotonic"),
            "user_manager_to_graphical_us":login,
            "codec":read("/sys/block/zram0/comp_algorithm"),
            "swappiness":read("/proc/sys/vm/swappiness"),
            "page_cluster":read("/proc/sys/vm/page-cluster")
        })
    );
    phase("control", foreground, 20, || true)?;
    if load.is_empty() {
        return Ok(());
    }
    let worker = thread::scope(|scope| -> Result<_, Box<dyn std::error::Error>> {
        let handle = scope.spawn(move || -> Result<u128, String> {
            let started = Instant::now();
            if let [mode, dir] = load
                && mode == "--storage"
            {
                storage(Path::new(dir)).map_err(|e| e.to_string())
            } else if let [mode, high] = load
                && mode == "--memory-high"
            {
                memory_scope(high).map_err(|e| e.to_string())
            } else {
                run(load, Stdio::null()).map_err(|e| e.to_string())
            }?;
            Ok(started.elapsed().as_micros())
        });
        phase("during", foreground, usize::MAX, || !handle.is_finished())?;
        Ok(handle.join().map_err(|_| "worker panicked")??)
    })?;
    println!("{}", json!({"workload_us":worker}));
    phase("recovery", foreground, 20, || true)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn latency_includes_the_tail() {
        assert!(summary(vec![])["p95_us"].is_null());
        assert_eq!(summary((1..=20).rev().collect())["p95_us"], 19);
        assert!(memory_scope("1").is_err());
    }
    #[test]
    fn small_package_database() -> io::Result<()> {
        assert!(page_sample(io::empty()).is_err());
        let block = page_sample(&b"abc"[..])?;
        assert_eq!(block.len(), 1024 * 1024);
        assert_eq!(&block[..6], b"abcabc");
        Ok(())
    }
    #[test]
    fn telemetry() {
        assert_eq!(
            pressure("some avg10=1 total=32\nfull total=0", "full"),
            Some(0)
        );
        assert_eq!(pressure("some total=3", "full"), None);
        assert_eq!(counter("MemAvailable: 123 kB", "MemAvailable:"), Some(123));
        assert_eq!(zram("8192 1024 4096 0")["effective_ratio"], 2.0);
        assert!(zram("0 0 0")["ratio"].is_null());
        assert!(zram("").is_null());
        assert_eq!(summary((1..=20).collect())["p95_us"], 19);
    }
}
