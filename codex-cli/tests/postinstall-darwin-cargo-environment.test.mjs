// The macOS postinstall builds the CLI on the user's Mac. Cargo's built-in
// git client cannot fetch every vendored submodule, so the install asks for
// the system git — unless the environment already carries an answer.
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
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

const scratch = mkdtempSync(path.join(tmpdir(), "codex-vl-cargo-env-test-"));
process.on("exit", () => rmSync(scratch, { recursive: true, force: true }));

const scriptCopy = path.join(scratch, "postinstall_darwin_build.js");
writeFileSync(scriptCopy, readFileSync(scriptSource));
writeFileSync(path.join(scratch, "package.json"), '{"type":"commonjs"}\n');

const postinstall = createRequire(import.meta.url)(scriptCopy);
const COMMIT = "0123456789abcdef0123456789abcdef01234567";
const v8 = { archive: "/v8/librusty_v8.a.gz", binding: "/v8/src_binding.rs" };

test("no CPU is pinned when the environment asks for nothing", () => {
  const env = postinstall.cargoEnvironment({ PATH: "/usr/bin" }, COMMIT, v8);
  assert.equal(env.RUSTFLAGS, undefined);
  assert.equal(env.CARGO_NET_GIT_FETCH_WITH_CLI, "true");
  assert.equal(env.STABLE_GIT_COMMIT, COMMIT);
});

test("the flags of the caller are passed through untouched", () => {
  for (const flags of ["-C debuginfo=0", "-C target-cpu=apple-m1"]) {
    const env = postinstall.cargoEnvironment(
      { PATH: "/usr/bin", RUSTFLAGS: flags },
      COMMIT,
      v8,
    );
    assert.equal(env.RUSTFLAGS, flags, `"${flags}" must survive as it is`);
    assert.equal(env.STABLE_GIT_COMMIT, COMMIT);
  }
});

test("the system git is used when the environment says nothing", () => {
  const env = postinstall.cargoEnvironment({ PATH: "/usr/bin" }, COMMIT, v8);
  assert.equal(env.CARGO_NET_GIT_FETCH_WITH_CLI, "true");
  // The stamp is still the package's, written after the inherited entries.
  assert.equal(env.STABLE_GIT_COMMIT, COMMIT);
  assert.equal(env.PATH, "/usr/bin");
});

test("an answer already in the environment is kept", () => {
  for (const answer of ["false", "0", "no"]) {
    const inherited = {
      PATH: "/usr/bin",
      CARGO_NET_GIT_FETCH_WITH_CLI: answer,
    };
    const env = postinstall.cargoEnvironment(inherited, COMMIT, v8);
    assert.equal(
      env.CARGO_NET_GIT_FETCH_WITH_CLI,
      answer,
      `an inherited "${answer}" must win`,
    );
    assert.equal(env.STABLE_GIT_COMMIT, COMMIT);
    assert.equal(
      inherited.CARGO_NET_GIT_FETCH_WITH_CLI,
      answer,
      "the environment of the caller must not be modified",
    );
  }
});

test("the stamp is unchanged by the git setting", () => {
  const other = "fedcba9876543210fedcba9876543210fedcba98";
  const withAnswer = postinstall.cargoEnvironment(
    { CARGO_NET_GIT_FETCH_WITH_CLI: "false" },
    other,
    v8,
  );
  const withoutAnswer = postinstall.cargoEnvironment({}, other, v8);
  for (const env of [withAnswer, withoutAnswer]) {
    assert.equal(env.STABLE_GIT_COMMIT, other);
    assert.equal(env.RUSTY_V8_ARCHIVE, v8.archive);
    assert.equal(env.RUSTY_V8_SRC_BINDING_PATH, v8.binding);
  }
});
