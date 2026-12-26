use task_runner

let root = process.script_path()?.resolve()?.parent().parent()

let cargo_build = ["cargo", "build", "--release", "--locked", "--manifest-path", "play/Cargo.toml", "--target-dir", "play/target"]
let cargo_test = ["cargo", "test", "--locked", "--manifest-path", "play/Cargo.toml", "--target-dir", "play/target"]

let catalog = task_runner.Catalog(
  steps: [
    task_runner.Step(name: "web", needs: [], resources: ["play-web", "play-packages"], effects: [.Write, .Network],
                     action: .Argv(["sh", "play/web/build.sh"])),
    task_runner.Step(name: "binary", needs: ["web"], resources: ["play-target"], effects: [.Write, .Network],
                     action: .Argv(cargo_build)),
    task_runner.Step(name: "bindings", needs: ["web"], resources: ["play-target"], effects: [.Write, .Network],
                     action: .Argv(["env", "UPDATE_BINDINGS=1", @cargo_test, "--lib", "contract"])),
    task_runner.Step(name: "packages", needs: [], resources: ["play-packages"], effects: [.Write, .Network],
                     action: .Argv(["pnpm", "--dir", "play/web", "install", "--frozen-lockfile", "--prefer-offline"])),
    task_runner.Step(name: "types", needs: ["packages"], resources: ["play-types"], effects: [.Write],
                     action: .Argv(["pnpm", "--dir", "play/web", "run", "types"])),
    task_runner.Step(name: "lint", needs: ["packages", "types"], resources: ["play-types"], effects: [],
                     action: .Argv(["pnpm", "--dir", "play/web", "run", "lint"])),
    task_runner.Step(name: "rust-check", needs: ["web"], resources: ["play-target"], effects: [.Write, .Network],
                     action: .Argv(["cargo", "check", "--config", "build.warnings='deny'", "--locked", "--all-targets", "--manifest-path", "play/Cargo.toml", "--target-dir", "play/target"])),
    task_runner.Step(name: "tests", needs: ["web"], resources: ["play-target"], effects: [.Write, .Network],
                     action: .Argv(cargo_test)),
    task_runner.Step(name: "conformance-client", needs: ["packages"], resources: ["play-target"], effects: [.Write],
                     action: .Argv(["node", "play/web/bundle.mjs", "conformance", "../target/conformance"])),
    task_runner.Step(name: "conformance", needs: ["conformance-client", "web"], resources: ["play-target"], effects: [.Write, .Network],
                     action: .Argv([@cargo_test, "--release", "--test", "conformance", "--", "--ignored", "--nocapture"])),
    task_runner.Step(name: "browser", needs: ["web"], resources: ["play-target"], effects: [.Write, .Network],
                     action: .Argv([@cargo_test, "--release", "--test", "browser", "--", "--ignored", "--nocapture"])),
  ],
  tasks: [
    task_runner.Task(name: "play-build", summary: "build the page and the native executable", targets: ["binary"]),
    task_runner.Task(name: "play-bindings", summary: "regenerate the TypeScript session contract from Rust", targets: ["bindings"]),
    task_runner.Task(name: "play-check", summary: "type-check, lint and test Porygon Play", targets: ["types", "lint", "rust-check", "tests"]),
    task_runner.Task(name: "play-conformance", summary: "compare the engine, the page and Showdown over whole battles", targets: ["conformance"]),
    task_runner.Task(name: "play-browser-test", summary: "play whole battles by clicking a real browser", targets: ["browser"]),
  ],
)

let interrupted = fs.temp_sibling(fp"{env.get_or("TMPDIR", "/tmp")?}/porygon-tasks")?
defer task_runner.reraise(interrupted)

on SIGHUP [fs, process, error] {
  interrupted.write("HUP")
  exit 129
}

on SIGINT [fs, process, error] {
  interrupted.write("INT")
  exit 130
}

on SIGQUIT [fs, process, error] {
  interrupted.write("QUIT")
  exit 131
}

on SIGTERM [fs, process, error] {
  interrupted.write("TERM")
  exit 143
}

proc apply(name: Str) {
  task_runner.execute(catalog, root, name)
}

exit task_runner.run_cli(catalog, root, args, apply)?
