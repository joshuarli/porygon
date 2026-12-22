use porygon::{contract::Fnv1a, shard::hex, teams::OPPONENT_MASK};
use std::{env,fs,os::unix::process::CommandExt,path::{Path,PathBuf},process::{Command,ExitCode,Stdio},
          sync::atomic::{AtomicUsize,Ordering},thread};

#[path = "../src/interrupt.rs"]
mod interrupt;
#[path = "../../../crates/porygon/examples/arena/runner.rs"]
mod runner;
use runner::{ResultBox,launch,publish,receipt};
#[path = "../../../crates/porygon/examples/arena/window_plan.rs"]
mod plan;

struct Run<'a> {
    agent: PathBuf,
    checker: PathBuf,
    policy: &'a str,
    opponent: &'a str,
    sample: &'a str,
    first: u64,
    pairs: usize,
    root: &'a Path,
}

fn digest(paths: &[PathBuf]) -> ResultBox<String> {
    let mut id=Fnv1a::new();
    for path in paths {
        let name=path.file_name().ok_or("missing file name")?.as_encoded_bytes();
        id.write(&(name.len() as u64).to_le_bytes());
        id.write(name);
        let bytes=fs::read(path)?;
        id.write(&(bytes.len() as u64).to_le_bytes());
        id.write(&bytes);
    }
    Ok(hex(&id.digest()))
}

fn seal(dir: &Path) -> ResultBox<String> {
    let mut paths=fs::read_dir(dir)?.map(|e|e.map(|entry|entry.path())).collect::<std::io::Result<Vec<_>>>()?;
    paths.sort_unstable();
    digest(&paths)
}

fn schedule(first: u64, pairs: usize, workers: usize) -> ResultBox<()> {
    if !(1..=64).contains(&workers) { return Err("workers must be 1..=64".into()); }
    if !(1..=16384).contains(&pairs) { return Err("expected 1..=16384 pairs".into()); }
    let end=first.checked_add(pairs as u64).ok_or("seed overflow")?;
    if (first..end).any(|s|(first..end).contains(&(s^OPPONENT_MASK))) {
        return Err("mirrored seeds".into());
    }
    Ok(())
}

fn resume(attempt: &Path, ready: &Path) -> ResultBox<bool> {
    if !attempt.try_exists()? && !ready.try_exists()? { return Ok(false); }
    let proof=fs::read_to_string(attempt.join("verified"))
        .map_err(|e|format!("incomplete attempt {}: {e}",attempt.display()))?;
    let pending=attempt.join("pending");
    let published=ready.try_exists()?;
    if published && pending.try_exists()? { return Err("duplicate block".into()); }
    let dir=if published { ready } else { &pending };
    if proof!=seal(dir)? { return Err(format!("changed block {}",dir.display()).into()); }
    if !published { fs::rename(pending,ready)?; }
    Ok(true)
}

impl Run<'_> {
    fn command(&self, i: usize, identify: bool) -> Command {
        let offset=i*plan::SIZE;
        let n=(self.pairs-offset).min(plan::SIZE);
        let mut cmd=launch(&self.agent,self.policy,identify);
        cmd.args([self.opponent,self.sample,"adjudicate"])
            .arg((self.first+offset as u64).to_string()).arg(n.to_string());
        cmd
    }

    fn paths(&self, i: usize) -> (PathBuf,PathBuf) {
        let name=format!("{i:04}");
        (self.root.join("attempts").join(&name),self.root.join("blocks").join(name))
    }

    fn play(&self, i: usize, id: &str) -> ResultBox<()> {
        let (attempt,ready)=self.paths(i);
        fs::create_dir(&attempt)?;
        let pending=attempt.join("pending");
        let log=fs::File::create_new(attempt.join("play.log"))?;
        let status=self.command(i,false).arg(&pending)
            .process_group(0).stdin(Stdio::null()).stderr(log).status()?;
        if !status.success() { return Err(format!("arena failed ({status}), see {}",attempt.display()).into()); }
        let offset=i*plan::SIZE;
        let count=(self.pairs-offset).min(plan::SIZE);
        receipt(&pending,self.first+offset as u64,count as u64,id)?;
        let status=Command::new(&self.checker).arg("deadlines").arg(&pending)
            .process_group(0).stdout(Stdio::null()).status()?;
        if !status.success() { return Err(format!("clock or game replay failed at block {i}").into()); }
        publish(&attempt.join("verified"),seal(&pending)?.as_bytes())?;
        fs::rename(pending,ready)?;
        Ok(())
    }

    fn collect(&self, id: &str, workers: usize) -> ResultBox<()> {
        let mut jobs=Vec::new();
        for i in 0..self.pairs.div_ceil(plan::SIZE) {
            if interrupt::pending() { return Ok(()); }
            let (attempt,ready)=self.paths(i);
            if !resume(&attempt,&ready)? { jobs.push(i); }
        }
        println!("blocks_to_play={}",jobs.len());
        let next=AtomicUsize::new(0);
        thread::scope(|scope| {
            let spawn=||scope.spawn(|| -> Result<(),String> {
                while let Some(&i)=jobs.get(next.fetch_add(1,Ordering::Relaxed)) {
                    if interrupt::pending() { break; }
                    if let Err(e)=self.play(i,id) {
                        next.store(jobs.len(),Ordering::Relaxed);
                        return Err(format!("block {i}: {e}"));
                    }
                }
                Ok(())
            });
            let handles=(0..workers.min(jobs.len())).map(|_|spawn()).collect::<Vec<_>>();
            for h in handles { h.join().map_err(|_|"arena worker panicked")??; }
            Ok(())
        })
    }
}

const ARGS: [(&str,&str,&str);9] = [
    ("TRANSFER","Path to the transfer verifier","target/release/examples/transfer"),
    ("POLICY","Guarded projection player","projection:guarded-fitted-replies:5"),
    ("OPPONENT","v11 adapter and team prior","v11:prior"),
    ("SAMPLE_MS","Foul Play time per sample, 1..1000 ms","5"),
    ("FIRST","First consecutive team seed","1101004800"),
    ("PAIRS","Number of pairs, 1..16384","33"),
    ("WORKERS","Concurrent blocks, 1..64","1"),
    ("TARGET","costs to withhold scores or 35, 50, 55, 60, 70 for both lower bounds","costs"),
    ("OUT","New window directory or identical configuration to resume","rehearsal"),
];

fn help() {
    println!("window {}\nRun mirrored v11 blocks with symmetric 250 ms CPU adjudication.",ARGS.map(|p|p.0).join(" "));
    for (name,description,_) in ARGS { println!("  {name:<10} {description}"); }
    println!("Set PORYGON_SEARCH_BIN to the staged search executable.
Every window requires matched CPU and both reliability gates.
Ctrl-C finishes active {}-pair blocks, then exits by SIGINT (130). Repeat to force exit.
Rerun with identical inputs to resume. A failed attempt stops the window without replacement.
Use -h or --help for help and -v or --version for the build.
Example: window {}",plan::SIZE,ARGS.map(|p|p.2).join(" "));
}

fn parse(args: &[String;ARGS.len()]) -> ResultBox<(u64,usize,usize)> {
    let [_,policy,opponent,sample,seed,n,jobs,gate,_]=args;
    if !policy.starts_with("projection:guarded-") { return Err("POLICY must use projection:guarded-".into()); }
    if !opponent.starts_with("v11:") || opponent.len()==4 { return Err("expected OPPONENT v11:PRIOR".into()); }
    if !matches!(sample.parse::<u32>(),Ok(1..=1000)) { return Err("SAMPLE_MS must be 1..1000".into()); }
    let first=seed.parse().map_err(|_|"invalid FIRST")?;
    let pairs=n.parse().map_err(|_|"invalid PAIRS")?;
    let workers=jobs.parse().map_err(|_|"invalid WORKERS")?;
    schedule(first,pairs,workers)?;
    plan::target(gate).map_err(|e|format!("TARGET: {e}"))?;
    Ok((first,pairs,workers))
}

fn run(args: &[String;ARGS.len()], (first,pairs,workers):(u64,usize,usize)) -> ResultBox<()> {
    let [transfer,policy,opponent,sample,seed,n,_,gate,out]=args;
    let exe=env::current_exe()?;
    let agent=fs::canonicalize(env::var_os("PORYGON_SEARCH_BIN").ok_or("set PORYGON_SEARCH_BIN")?)?;
    let checker=fs::canonicalize(transfer)?;
    let hash=digest(&[exe,agent.clone(),checker.clone()])?;
    let root=Path::new(out);
    let trial=Run {agent,checker,policy,opponent,sample,first,pairs,root};
    if interrupt::pending() { return Ok(()); }
    let identity=trial.command(0,true).arg("-").output()?;
    if !identity.status.success() { return Err(String::from_utf8(identity.stderr)?.into()); }
    let id=String::from_utf8(identity.stdout)?;
    let id=id.trim();
    porygon::shard::parse_hex32(id)?;
    if interrupt::pending() { return Ok(()); }
    fs::create_dir_all(root)?;
    let config=root.join("config");
    if !config.try_exists()? && fs::read_dir(root)?.next().is_some() {
        return Err("cannot adopt a nonempty directory without a window configuration".into());
    }
    let text=format!("deadline-window-1 {hash} {id} {first} {pairs} {workers} {gate}\n");
    publish(&config,text.as_bytes())?;
    let lock=fs::File::open(&config)?;
    lock.try_lock()?;
    let blocks=root.join("blocks");
    fs::create_dir_all(&blocks)?;
    fs::create_dir_all(root.join("attempts"))?;
    trial.collect(id,workers)?;
    if interrupt::pending() { return Ok(()); }
    let status=Command::new(&trial.checker).args(["deadline-window",id,seed,n,gate]).arg(blocks).status()?;
    if !status.success() { return Err("deadline window rejected".into()); }
    Ok(())
}

fn main() -> ExitCode {
    let args=env::args_os().skip(1).map(|s|s.into_string()).collect::<Result<Vec<_>,_>>();
    let usage=|message:&str| {
        eprintln!("window: {message}. See window -h");
        ExitCode::from(2)
    };
    let Ok(args)=args else { return usage("expected UTF-8 arguments"); };
    if args.is_empty() || args.iter().any(|s|matches!(s.as_str(),"-h" | "--help")) {
        help();
        return ExitCode::SUCCESS;
    }
    if matches!(args.as_slice(),[version] if matches!(version.as_str(),"-v" | "--version")) {
        let mut id=Fnv1a::new();
        id.write(include_bytes!("window.rs"));
        id.write(include_bytes!("../src/interrupt.rs"));
        id.write(include_bytes!("../../../crates/porygon/examples/arena/runner.rs"));
        id.write(include_bytes!("../../../crates/porygon/examples/arena/window_plan.rs"));
        println!("window {} (source {})",env!("CARGO_PKG_VERSION"),hex(&id.digest()));
        return ExitCode::SUCCESS;
    }
    if args.len()!=ARGS.len() {
        return usage(&ARGS.get(args.len()).map_or_else(||"unexpected extra argument".into(),|p|format!("missing {}",p.0)));
    }
    let args=args.as_slice().try_into().expect("checked arguments");
    let parsed=match parse(args) { Ok(p)=>p, Err(e)=>return usage(&e.to_string()) };
    let result=interrupt::watch_signals().map_err(Into::into).and_then(|_|run(args,parsed));
    interrupt::checkpoint();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => { eprintln!("{e}"); ExitCode::FAILURE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_matches_play() {
        let example=ARGS.map(|p|p.2.to_string());
        assert_eq!(parse(&example).unwrap(),(1101004800,33,1));
        for (i,p) in ARGS.iter().enumerate() {
            assert!(!ARGS[..i].iter().any(|earlier|earlier.0==p.0));
        }
        for (i,v) in [(1,"projection:raw"),(2,"v10:x"),(2,"v11:"),(3,"0"),(3,"1001"),(7,"51")] {
            let mut args=example.clone();
            args[i]=v.into();
            assert!(parse(&args).is_err());
        }
    }

    #[test]
    fn reject_invalid_schedules() {
        assert!(schedule(0,33,2).is_ok());
        for (start,n,w) in [(u64::MAX,1,1),(1,0,1),(1,1,0),(1,1,65)] {
            assert!(schedule(start,n,w).is_err());
        }
    }

    #[test]
    fn interrupted_before_dispatch() {
        use std::os::unix::process::ExitStatusExt;
        if env::var_os("PORYGON_TEST_WINDOW_INTERRUPT").is_some() {
            interrupt::watch_signals().unwrap();
            // SAFETY: the child owns the signal handler and uses a valid termination signal.
            assert_eq!(unsafe { libc::raise(libc::SIGTERM) },0);
            let trial=Run {
                agent:PathBuf::new(),checker:PathBuf::new(),policy:"",opponent:"",sample:"5",
                first:1,pairs:33,root:Path::new("unavailable"),
            };
            trial.collect("",1).unwrap();
            interrupt::checkpoint();
            panic!("signal was lost");
        }
        let child=Command::new(env::current_exe().unwrap())
            .args(["--exact","tests::interrupted_before_dispatch","--nocapture"])
            .env("PORYGON_TEST_WINDOW_INTERRUPT","1").output().unwrap();
        assert_eq!(child.status.signal(),Some(libc::SIGTERM));
        assert!(String::from_utf8(child.stderr).unwrap().contains("saved work kept"));
    }

    #[test]
    fn only_resume_a_verified_unmodified_attempt() {
        let root=env::temp_dir().join(format!("lab-resume-{}",std::process::id()));
        fs::create_dir(&root).unwrap();
        let attempt=root.join("attempt");
        let ready=root.join("ready");
        assert!(!resume(&attempt,&ready).unwrap());
        fs::create_dir(&attempt).unwrap();
        let pending=attempt.join("pending");
        fs::create_dir(&pending).unwrap();
        fs::write(pending.join("decisions.tsv"),"original").unwrap();
        assert!(resume(&attempt,&ready).is_err());
        publish(&attempt.join("verified"),seal(&pending).unwrap().as_bytes()).unwrap();
        assert!(resume(&attempt,&ready).unwrap());
        assert!(resume(&attempt,&ready).unwrap());
        fs::rename(ready.join("decisions.tsv"),ready.join("other.tsv")).unwrap();
        assert!(resume(&attempt,&ready).is_err());
        fs::rename(ready.join("other.tsv"),ready.join("decisions.tsv")).unwrap();
        fs::write(ready.join("decisions.tsv"),"withheld").unwrap();
        assert!(resume(&attempt,&ready).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
