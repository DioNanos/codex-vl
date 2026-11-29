// The macOS package compiles its CLI on the user's Mac at install time. The CLI
// and the voice helper handshake on the build commit stamped into each binary,
// and the helper - compiled in CI - refuses a CLI that reports the "dev"
// placeholder instead. Three steps keep the two in step: the commit is read
// from the packaged voice manifest, it reaches cargo's environment, and the
// built binary is checked for it. Nothing here is built or downloaded.
//
// The postinstall ships inside a package whose package.json declares no "type",
// so it is CommonJS - while codex-cli/package.json here is "type": "module".
// Copy the script next to a CommonJS package.json to load it as a library.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import {
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  statSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "..",
  "..",
);
const scriptSource = path.join(
  repoRoot,
  "codex-cli",
  "scripts",
  "postinstall_darwin_build.js",
);

const scratch = mkdtempSync(path.join(tmpdir(), "codex-vl-build-commit-test-"));
process.on("exit", () => rmSync(scratch, { recursive: true, force: true }));

const scriptCopy = path.join(scratch, "postinstall_darwin_build.js");
writeFileSync(scriptCopy, readFileSync(scriptSource));
writeFileSync(path.join(scratch, "package.json"), '{"type":"commonjs"}\n');

const postinstall = createRequire(import.meta.url)(scriptCopy);
const COMMIT = "0123456789abcdef0123456789abcdef01234567";
const v8 = { archive: "/v8/librusty_v8.a.gz", binding: "/v8/src_binding.rs" };

// --- the voice manifest -----------------------------------------------------

function packageWithVoiceManifest(contents) {
  const packageDir = mkdtempSync(path.join(scratch, "package-"));
  const voiceDir = path.join(packageDir, "codex-resources", "voice");
  mkdirSync(voiceDir, { recursive: true });
  if (contents !== undefined) {
    writeFileSync(path.join(voiceDir, "manifest.json"), contents);
  }
  return packageDir;
}

const voiceManifest = (fields) =>
  `${JSON.stringify({ schemaVersion: 1, ...fields }, null, 2)}\n`;

test("the build commit is the one of the packaged voice manifest", () => {
  const packageDir = packageWithVoiceManifest(
    voiceManifest({ buildCommit: COMMIT, appTarget: "aarch64-apple-darwin" }),
  );
  assert.equal(postinstall.readVoiceBuildCommit({ packageDir }), COMMIT);
});

test("a package without the voice manifest is an error, never an unstamped build", () => {
  assert.throws(
    () =>
      postinstall.readVoiceBuildCommit({
        packageDir: packageWithVoiceManifest(undefined),
      }),
    /voice manifest is not readable.*buildCommit the CLI cannot be stamped/,
  );
  assert.throws(
    () => postinstall.readVoiceBuildCommit({}),
    /package directory is required/,
  );
});

test("a voice manifest that is not JSON is an error", () => {
  const packageDir = packageWithVoiceManifest("{ not json\n");
  assert.throws(
    () => postinstall.readVoiceBuildCommit({ packageDir }),
    /voice manifest .* is not valid JSON/,
  );
});

for (const [label, contents] of [
  ["without a buildCommit", voiceManifest({})],
  ["with an empty buildCommit", voiceManifest({ buildCommit: "" })],
  ["with a short buildCommit", voiceManifest({ buildCommit: "0123456789" })],
  [
    "with an uppercase buildCommit",
    voiceManifest({ buildCommit: COMMIT.toUpperCase() }),
  ],
  [
    "with a buildCommit that is not hexadecimal",
    voiceManifest({ buildCommit: "z".repeat(40) }),
  ],
  [
    "with a buildCommit that is not a string",
    voiceManifest({ buildCommit: 12345 }),
  ],
  ["that is not an object", "null\n"],
]) {
  test(`a voice manifest ${label} is an error`, () => {
    const packageDir = packageWithVoiceManifest(contents);
    assert.throws(
      () => postinstall.readVoiceBuildCommit({ packageDir }),
      /carries no usable buildCommit/,
    );
  });
}

// --- the environment cargo receives ----------------------------------------

test("cargo gets the stamp of the package, not the one of the user's shell", () => {
  const inherited = {
    PATH: "/usr/bin",
    RUSTFLAGS: "-C debuginfo=0",
    STABLE_GIT_COMMIT: "f".repeat(40),
  };
  const env = postinstall.cargoEnvironment(inherited, COMMIT, v8);
  assert.equal(env.STABLE_GIT_COMMIT, COMMIT);
  assert.equal(env.PATH, "/usr/bin");
  // The flags of the caller are passed through as they are.
  assert.equal(env.RUSTFLAGS, "-C debuginfo=0");
  assert.equal(env.RUSTY_V8_ARCHIVE, v8.archive);
  assert.equal(env.RUSTY_V8_SRC_BINDING_PATH, v8.binding);
  assert.equal(
    inherited.STABLE_GIT_COMMIT,
    "f".repeat(40),
    "the environment of the caller must not be modified",
  );

  const other = "fedcba9876543210fedcba9876543210fedcba98";
  assert.equal(
    postinstall.cargoEnvironment({}, other, v8).STABLE_GIT_COMMIT,
    other,
  );
});

test("cargo is started for the CLI with exactly that environment", () => {
  const calls = [];
  const env = postinstall.cargoEnvironment({ PATH: "/usr/bin" }, COMMIT, v8);
  const cwd = mkdtempSync(path.join(scratch, "cwd-"));
  const started = postinstall.buildCli({
    env,
    cwd,
    run: (command, args, options) => {
      calls.push({ command, args, options });
      return { status: 0 };
    },
  });
  assert.equal(started.status, 0);
  assert.deepEqual(calls, [
    {
      command: "cargo",
      args: [
        "build",
        "--manifest-path",
        path.join(tmpdir(), "codex-rs", "Cargo.toml"),
        "--target",
        "aarch64-apple-darwin",
        "--release",
        "-p",
        "codex-cli",
        "-p",
        "codex-code-mode-host",
      ],
      options: { cwd, env, stdio: "inherit" },
    },
  ]);
  assert.equal(calls[0].options.env.STABLE_GIT_COMMIT, COMMIT);

  const failed = postinstall.buildCli({
    env,
    cwd,
    run: () => ({ status: 101 }),
  });
  assert.equal(failed.status, 101, "the exit of cargo is passed on unchanged");
});

// --- the built binary -------------------------------------------------------

const CHUNK = 4096;
const SIZE = CHUNK * 5 + 123;
const WANTED = Buffer.from(COMMIT, "utf8");
let binaries = 0;

// Bytes no commit can appear in by chance.
function noise(length) {
  const bytes = Buffer.alloc(length);
  let state = 7;
  for (let index = 0; index < length; index += 1) {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    bytes[index] = state >>> 24;
  }
  return bytes;
}

function binaryOf(bytes) {
  binaries += 1;
  const file = path.join(scratch, `binary-${binaries}.bin`);
  writeFileSync(file, bytes);
  return file;
}

test("the stamp is found wherever it falls, also across two reads", () => {
  const offsets = [
    0,
    1,
    CHUNK - 1,
    CHUNK - 20,
    CHUNK,
    2 * CHUNK - 1,
    SIZE - WANTED.length,
  ];
  for (const at of offsets) {
    const bytes = noise(SIZE);
    WANTED.copy(bytes, at);
    assert.equal(
      postinstall.binaryCarriesBuildCommit(binaryOf(bytes), COMMIT, {
        chunkSize: CHUNK,
      }),
      true,
      `the stamp at offset ${at} was not found`,
    );
  }
});

test("a binary without the stamp says so", () => {
  const unstamped = binaryOf(noise(SIZE));
  assert.equal(
    postinstall.binaryCarriesBuildCommit(unstamped, COMMIT, {
      chunkSize: CHUNK,
    }),
    false,
  );
  assert.equal(
    postinstall.binaryCarriesBuildCommit(binaryOf(Buffer.alloc(0)), COMMIT, {
      chunkSize: CHUNK,
    }),
    false,
  );
});

test("a stamp cut off at the end of the binary is not a match", () => {
  const bytes = noise(SIZE);
  WANTED.copy(bytes, SIZE - 1);
  assert.equal(
    postinstall.binaryCarriesBuildCommit(binaryOf(bytes), COMMIT, {
      chunkSize: CHUNK,
    }),
    false,
  );
});

test("a binary shorter than a read is read whole", () => {
  assert.equal(
    postinstall.binaryCarriesBuildCommit(binaryOf(WANTED), COMMIT, {
      chunkSize: CHUNK,
    }),
    true,
  );
  assert.equal(
    postinstall.binaryCarriesBuildCommit(binaryOf(Buffer.from("dev")), COMMIT, {
      chunkSize: CHUNK,
    }),
    false,
  );
});

// --- the install ------------------------------------------------------------

test("requiring the script runs no install, and exposes the steps", () => {
  // Probed in a child process: a script that ran its install on require would
  // exit here, and take the test runner with it without a readable failure.
  const probe = spawnSync(
    process.execPath,
    [
      "-e",
      `const m = require(${JSON.stringify(scriptCopy)}); process.stdout.write(Object.keys(m).join(","));`,
    ],
    { encoding: "utf8" },
  );
  assert.equal(probe.status, 0, probe.stderr);
  for (const name of [
    "readVoiceBuildCommit",
    "cargoEnvironment",
    "buildCli",
    "binaryCarriesBuildCommit",
    "publishBuiltCli",
  ]) {
    assert.match(
      probe.stdout || "",
      new RegExp(name),
      `postinstall_darwin_build.js must export ${name}, and must not run the ` +
        "install when required as a library",
    );
  }
});

// --- the built CLI: published only once it is proven ------------------------

const CLI_BINARIES = ["codex", "codex-code-mode-host"];
const OTHER_COMMIT = "fedcba9876543210fedcba9876543210fedcba98";

// What cargo leaves in the release directory: the two programs, `codex`
// carrying `stamp` when one is given.
function buildDir({ stamp, binaries = CLI_BINARIES } = {}) {
  const dir = mkdtempSync(path.join(scratch, "build-"));
  for (const binary of binaries) {
    const bytes = noise(2048);
    if (binary === "codex" && stamp) {
      Buffer.from(stamp, "utf8").copy(bytes, 1000);
    }
    writeFileSync(path.join(dir, binary), bytes);
  }
  return dir;
}

// The package as an earlier install left it, to prove it is left alone.
function earlierInstall() {
  const dir = mkdtempSync(path.join(scratch, "installed-"));
  for (const binary of CLI_BINARIES) {
    writeFileSync(path.join(dir, binary), `earlier ${binary}`);
  }
  return dir;
}

function assertUntouched(vendorCodexDir) {
  assert.deepEqual(
    readdirSync(vendorCodexDir).sort(),
    [...CLI_BINARIES].sort(),
  );
  for (const binary of CLI_BINARIES) {
    assert.equal(
      readFileSync(path.join(vendorCodexDir, binary), "utf8"),
      `earlier ${binary}`,
    );
  }
}

test("a built CLI that does not carry the stamp is refused, and nothing is published", () => {
  for (const stamp of [null, OTHER_COMMIT]) {
    const vendorCodexDir = earlierInstall();
    assert.throws(
      () =>
        postinstall.publishBuiltCli({
          releaseDir: buildDir({ stamp }),
          vendorCodexDir,
          buildCommit: COMMIT,
        }),
      /built CLI does not carry the package build commit/,
    );
    assertUntouched(vendorCodexDir);
  }
});

test("a build that lacks a program is refused, and nothing is published", () => {
  for (const missing of CLI_BINARIES) {
    const vendorCodexDir = earlierInstall();
    assert.throws(
      () =>
        postinstall.publishBuiltCli({
          releaseDir: buildDir({
            stamp: COMMIT,
            binaries: CLI_BINARIES.filter((binary) => binary !== missing),
          }),
          vendorCodexDir,
          buildCommit: COMMIT,
        }),
      /expected build output missing/,
    );
    assertUntouched(vendorCodexDir);
  }
});

test("a copy that fails leaves the earlier install as it was, with no remainder", () => {
  // A directory where a program is expected: reading it as a file fails.
  const releaseDir = buildDir({ stamp: COMMIT });
  const host = path.join(releaseDir, "codex-code-mode-host");
  rmSync(host);
  mkdirSync(host);
  const vendorCodexDir = earlierInstall();
  assert.throws(() =>
    postinstall.publishBuiltCli({
      releaseDir,
      vendorCodexDir,
      buildCommit: COMMIT,
    }),
  );
  assertUntouched(vendorCodexDir);
});

// With two earlier programs in place a publish renames four times: each
// earlier one aside, then each built one into place. The second of these is
// the last before any built program is in place, the fourth the first after
// one is.
const RENAMES_THAT_STOP_HALFWAY = [2, 4];

test("a rename that fails halfway puts the earlier programs back", () => {
  for (const failingCall of RENAMES_THAT_STOP_HALFWAY) {
    const releaseDir = buildDir({ stamp: COMMIT });
    const vendorCodexDir = earlierInstall();
    let renames = 0;
    assert.throws(
      () =>
        postinstall.publishBuiltCli({
          releaseDir,
          vendorCodexDir,
          buildCommit: COMMIT,
          steps: {
            rename(from, to) {
              renames += 1;
              if (renames === failingCall) {
                throw Object.assign(new Error(`EIO: rename ${from}`), {
                  code: "EIO",
                });
              }
              return renameSync(from, to);
            },
          },
        }),
      (error) => {
        assert.match(String(error.message), /EIO: rename/);
        // Said only when the earlier programs are back in place.
        assert.match(String(error.message), /the package is as it was before/);
        return true;
      },
      `rename ${failingCall}`,
    );
    assertUntouched(vendorCodexDir);
  }
});

test("a chmod that fails after the copy leaves no remainder", () => {
  const releaseDir = buildDir({ stamp: COMMIT });
  const vendorCodexDir = earlierInstall();
  assert.throws(
    () =>
      postinstall.publishBuiltCli({
        releaseDir,
        vendorCodexDir,
        buildCommit: COMMIT,
        steps: {
          chmod(file) {
            throw Object.assign(new Error(`EPERM: chmod ${file}`), {
              code: "EPERM",
            });
          },
        },
      }),
    (error) => {
      assert.match(String(error.message), /EPERM: chmod/);
      assert.match(String(error.message), /the package is as it was before/);
      return true;
    },
  );
  assertUntouched(vendorCodexDir);
});

test("when an earlier program cannot be put back, the error says so", () => {
  const releaseDir = buildDir({ stamp: COMMIT });
  const vendorCodexDir = earlierInstall();
  const second = path.join(vendorCodexDir, "codex-code-mode-host");
  const secondPartial = `${second}.partial`;
  const firstBackup = path.join(vendorCodexDir, "codex.previous");
  assert.throws(
    () =>
      postinstall.publishBuiltCli({
        releaseDir,
        vendorCodexDir,
        buildCommit: COMMIT,
        steps: {
          // The second built program never gets into place, and the first
          // earlier program cannot return.
          rename(from, to) {
            if (
              (from === secondPartial && to === second) ||
              from === firstBackup
            ) {
              throw Object.assign(new Error(`EIO: rename ${from}`), {
                code: "EIO",
              });
            }
            return renameSync(from, to);
          },
        },
      }),
    (error) => {
      assert.match(String(error.message), /EIO: rename/);
      assert.match(String(error.message), /could not be put back: codex\b/);
      assert.doesNotMatch(String(error.message), /as it was before|untouched/);
      // The two programs are not in the same state, and the error says
      // which is which instead of claiming a clean rollback.
      assert.match(String(error.message), /codex is the new program/);
      assert.match(
        String(error.message),
        /codex-code-mode-host is the previous program/,
      );
      assert.match(String(error.message), /codex\.previous/);
      return true;
    },
  );
  // What is left is what the error tells: the new first program, the earlier
  // one by its backup name, the second one as it was.
  assert.deepEqual(readdirSync(vendorCodexDir).sort(), [
    "codex",
    "codex-code-mode-host",
    "codex.previous",
  ]);
  assert.deepEqual(
    readFileSync(path.join(vendorCodexDir, "codex")),
    readFileSync(path.join(releaseDir, "codex")),
  );
  assert.equal(readFileSync(firstBackup, "utf8"), "earlier codex");
  assert.equal(readFileSync(second, "utf8"), "earlier codex-code-mode-host");
});

test("a first install that keeps the new program says it is the new one", () => {
  // No earlier programs at all: the first publication succeeds, the second
  // fails, and the new first program cannot be removed. Nothing on the disk
  // can tell it apart from an earlier program — the operations can.
  const releaseDir = buildDir({ stamp: COMMIT });
  const vendorCodexDir = mkdtempSync(path.join(scratch, "fresh-"));
  const first = path.join(vendorCodexDir, "codex");
  const second = path.join(vendorCodexDir, "codex-code-mode-host");
  const secondPartial = `${second}.partial`;
  assert.throws(
    () =>
      postinstall.publishBuiltCli({
        releaseDir,
        vendorCodexDir,
        buildCommit: COMMIT,
        steps: {
          rename(from, to) {
            if (from === secondPartial && to === second) {
              throw Object.assign(new Error(`EIO: rename ${from}`), {
                code: "EIO",
              });
            }
            return renameSync(from, to);
          },
          remove(file, options) {
            if (String(file) === first) {
              throw Object.assign(new Error(`EACCES: ${file}`), {
                code: "EACCES",
              });
            }
            return rmSync(file, options);
          },
        },
      }),
    (error) => {
      assert.match(String(error.message), /codex is the new program/);
      assert.match(String(error.message), /codex-code-mode-host is absent/);
      assert.doesNotMatch(String(error.message), /codex is the previous/);
      return true;
    },
  );
  assert.deepEqual(
    readFileSync(first),
    readFileSync(path.join(releaseDir, "codex")),
  );
});

test("the backup preflight runs before every build step of the install", () => {
  const dir = mkdtempSync(path.join(scratch, "preflight-"));
  // Nothing to stop for, then one earlier copy to stop for.
  assert.equal(postinstall.earlierCopiesFailure({ vendorCodexDir: dir }), null);
  writeFileSync(path.join(dir, "codex.previous"), "earlier codex");
  const message = postinstall.earlierCopiesFailure({ vendorCodexDir: dir });
  assert.match(String(message), /codex\.previous/);
  assert.match(String(message), /Nothing was touched/);
  // A dangling link is a leftover too: what is checked is the name.
  const linked = mkdtempSync(path.join(scratch, "preflight-link-"));
  symlinkSync(
    path.join(linked, "gone"),
    path.join(linked, "codex-code-mode-host.previous"),
  );
  assert.match(
    String(postinstall.earlierCopiesFailure({ vendorCodexDir: linked })),
    /codex-code-mode-host\.previous/,
  );
  // And the install calls it before anything is downloaded or compiled.
  const source = readFileSync(scriptSource, "utf8");
  const main = source
    .slice(
      source.indexOf("function main("),
      source.indexOf("if (require.main === module)"),
    )
    .replace(/\s+/g, " ");
  const preflight = main.indexOf("earlierCopiesFailure({ vendorCodexDir })");
  assert.notEqual(preflight, -1, "main() must run the backup preflight");
  for (const step of [
    "readVoiceBuildCommit({ packageDir: vendorTargetDir })",
    "downloading ${name}",
    "env: cargoEnvironment(process.env, buildCommit, {",
    "publishBuiltCli({ releaseDir, vendorCodexDir, buildCommit })",
    "provisionRipgrep({",
  ]) {
    const at = main.indexOf(step);
    assert.notEqual(at, -1, `main() must still contain "${step}"`);
    assert.ok(preflight < at, `the backup preflight must run before "${step}"`);
  }
});

test("a backup name that cannot be checked fails the preflight", () => {
  const dir = mkdtempSync(path.join(scratch, "preflight-error-"));
  // ENOENT is the one reading that means "there is no such name": the
  // install goes on.
  assert.equal(
    postinstall.earlierCopiesFailure({
      vendorCodexDir: dir,
      lstat() {
        throw Object.assign(new Error("ENOENT: no such file or directory"), {
          code: "ENOENT",
        });
      },
    }),
    null,
  );
  // Any other error is a check that could not be made: a name that cannot be
  // checked is never reported as absent, and the install stops before the
  // build names the path and the code.
  for (const code of ["EIO", "EACCES", "ENOTDIR"]) {
    assert.throws(
      () =>
        postinstall.earlierCopiesFailure({
          vendorCodexDir: dir,
          lstat() {
            throw Object.assign(new Error(`${code}: lstat failed`), { code });
          },
        }),
      (error) => {
        assert.match(String(error.message), new RegExp(code));
        assert.match(String(error.message), /codex\.previous/);
        assert.match(String(error.message), /Nothing was touched/);
        return true;
      },
      code,
    );
  }
});

test("a retry with the earlier copy already kept aside stops before touching anything", () => {
  const releaseDir = buildDir({ stamp: COMMIT });
  const vendorCodexDir = earlierInstall();
  const second = path.join(vendorCodexDir, "codex-code-mode-host");
  const secondPartial = `${second}.partial`;
  const backup = path.join(vendorCodexDir, "codex.previous");
  // The first attempt fails exactly as the one above: the new first program
  // is in place, the earlier one is kept aside, the second is untouched.
  assert.throws(() =>
    postinstall.publishBuiltCli({
      releaseDir,
      vendorCodexDir,
      buildCommit: COMMIT,
      steps: {
        rename(from, to) {
          if ((from === secondPartial && to === second) || from === backup) {
            throw Object.assign(new Error(`EIO: rename ${from}`), {
              code: "EIO",
            });
          }
          return renameSync(from, to);
        },
      },
    }),
  );
  const kept = readFileSync(backup);
  const first = readFileSync(path.join(vendorCodexDir, "codex"));
  const files = readdirSync(vendorCodexDir).sort();
  // The retry must not overwrite the earlier program with the one the failed
  // attempt left in place: it stops, and every byte stays where it was.
  assert.throws(
    () =>
      postinstall.publishBuiltCli({
        releaseDir,
        vendorCodexDir,
        buildCommit: COMMIT,
      }),
    (error) => {
      assert.match(String(error.message), /codex\.previous/);
      assert.match(String(error.message), /Nothing was touched/);
      return true;
    },
  );
  assert.deepEqual(readdirSync(vendorCodexDir).sort(), files);
  assert.deepEqual(readFileSync(backup), kept);
  assert.deepEqual(readFileSync(path.join(vendorCodexDir, "codex")), first);
  assert.equal(readFileSync(second, "utf8"), "earlier codex-code-mode-host");
});

test("a cleanup that fails after both programs are in place only warns", () => {
  const releaseDir = buildDir({ stamp: COMMIT });
  const vendorCodexDir = earlierInstall();
  const warnings = [];
  const write = process.stderr.write;
  process.stderr.write = (chunk, ...rest) => {
    warnings.push(String(chunk));
    return write.call(process.stderr, chunk, ...rest);
  };
  try {
    postinstall.publishBuiltCli({
      releaseDir,
      vendorCodexDir,
      buildCommit: COMMIT,
      steps: {
        // Only the earlier copies resist removal: the two programs are
        // already the new ones when this happens.
        remove(file, options) {
          if (String(file).endsWith(".previous")) {
            throw Object.assign(new Error(`EACCES: ${file}`), {
              code: "EACCES",
            });
          }
          return rmSync(file, options);
        },
      },
    });
  } finally {
    process.stderr.write = write;
  }
  // The install is not failed by a copy that would not go away.
  for (const binary of CLI_BINARIES) {
    assert.deepEqual(
      readFileSync(path.join(vendorCodexDir, binary)),
      readFileSync(path.join(releaseDir, binary)),
      `${binary} must be the new program`,
    );
  }
  const warning = warnings.join("");
  assert.match(warning, /warning/i);
  assert.match(warning, /codex\.previous/);
  assert.match(warning, /codex-code-mode-host\.previous/);
});

test("a built CLI that carries the stamp is published, executable", () => {
  const releaseDir = buildDir({ stamp: COMMIT });
  const vendorCodexDir = earlierInstall();
  postinstall.publishBuiltCli({
    releaseDir,
    vendorCodexDir,
    buildCommit: COMMIT,
  });
  assert.deepEqual(
    readdirSync(vendorCodexDir).sort(),
    [...CLI_BINARIES].sort(),
  );
  for (const binary of CLI_BINARIES) {
    const published = path.join(vendorCodexDir, binary);
    assert.deepEqual(
      readFileSync(published),
      readFileSync(path.join(releaseDir, binary)),
    );
    assert.notEqual(
      statSync(published).mode & 0o111,
      0,
      `${binary} must be executable`,
    );
  }
});

test("the install reads the commit before building, publishes the CLI after it, and checks the layout last", () => {
  // Whitespace is collapsed first: how a call is laid out must not decide
  // whether the install is found to use it.
  const source = readFileSync(scriptSource, "utf8");
  const main = source
    .slice(
      source.indexOf("function main("),
      source.indexOf("if (require.main === module)"),
    )
    .replace(/\s+/g, " ");
  const at = {
    read: main.indexOf(
      "buildCommit = readVoiceBuildCommit({ packageDir: vendorTargetDir })",
    ),
    download: main.indexOf("downloading ${name}"),
    build: main.indexOf("env: cargoEnvironment(process.env, buildCommit, {"),
    publish: main.indexOf(
      "publishBuiltCli({ releaseDir, vendorCodexDir, buildCommit })",
    ),
    packageManifest: main.indexOf(
      'path.join(root, "vendor", target, "codex-package.json")',
    ),
    ripgrep: main.indexOf("provisionRipgrep({"),
    layout: main.indexOf("const failure = packageLayoutFailure("),
    complete: main.indexOf("package layout complete"),
  };
  for (const [step, index] of Object.entries(at)) {
    assert.notEqual(index, -1, `main() must contain the "${step}" step`);
  }
  assert.ok(
    at.read < at.download,
    "the commit is read before anything is downloaded",
  );
  assert.ok(at.read < at.build, "the commit is read before the CLI is built");
  assert.ok(
    at.build < at.publish &&
      at.publish < at.packageManifest &&
      at.publish < at.ripgrep,
    "the CLI is published after the build, and before the package manifest " +
      "is written and ripgrep is provisioned",
  );
  assert.ok(
    at.ripgrep < at.layout && at.layout < at.complete,
    "the layout is checked after provisioning, and before the install " +
      "reports success",
  );
  // publishBuiltCli checks the stamp on the built binary before copying it.
  // The published file is never the one checked: by then the CLI would be
  // where the launcher starts it.
  assert.equal(
    main.indexOf("binaryCarriesBuildCommit(path.join(vendorCodexDir"),
    -1,
  );
  // Whether the earlier install survived a failure is for the publish to
  // say: only it knows. (One word is looked for: in the source it may be
  // split across two string literals.)
  assert.doesNotMatch(main, /untouched/);
});
