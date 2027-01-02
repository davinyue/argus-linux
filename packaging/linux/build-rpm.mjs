#!/usr/bin/env node
/**
 * Build an x86_64 binary RPM from the already staged Debian payload.
 * The DEB is extracted, never installed; RPM metadata, dependencies and
 * lifecycle scripts are generated independently of Debian's maintainer scripts.
 */
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const REPO_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const NORMAL_NAME = "argus-linux";
const PREVIEW_NAME = "argus-linux-npu-preview";
const APP_ID = "dev.argus.taskmanager";
const ICON_SIZES = [16, 24, 32, 48, 64, 256];
const UNIT_NAMES = [
  "argus-rapl.socket",
  "argus-rapl.service",
  "argus-privileged.socket",
  "argus-privileged.service",
];

function parseArgs(argv) {
  const opts = { deb: null, outDir: null, preview: null, checksums: false };
  for (let i = 0; i < argv.length; i += 1) {
    const flag = argv[i];
    if (flag === "--deb" || flag === "--out-dir" || flag === "--preview") {
      const value = argv[++i];
      if (!value || value.startsWith("--")) throw new Error(`Missing value for ${flag}`);
      if (flag === "--deb") opts.deb = path.resolve(value);
      if (flag === "--out-dir") opts.outDir = path.resolve(value);
      if (flag === "--preview") opts.preview = value;
    } else if (flag === "--checksums") {
      opts.checksums = true;
    } else if (flag === "--help" || flag === "-h") {
      console.log("Usage: node packaging/linux/build-rpm.mjs --deb <amd64.deb> [--out-dir <dir>] [--preview <commit-sha>] [--checksums]");
      process.exit(0);
    } else {
      throw new Error(`Unknown argument: ${flag}`);
    }
  }
  if (!opts.deb) throw new Error("--deb is required");
  if (opts.preview && !/^[0-9a-f]{7,40}$/.test(opts.preview)) {
    throw new Error("--preview must be an exact lowercase Git commit SHA or short SHA");
  }
  if (!opts.outDir) opts.outDir = path.dirname(opts.deb);
  return opts;
}

function run(cmd, args, options = {}) {
  return execFileSync(cmd, args, { encoding: "utf8", ...options });
}

function debField(file, field) {
  return run("dpkg-deb", ["--field", file, field]).trim();
}

function ensureParent(file) {
  fs.mkdirSync(path.dirname(file), { recursive: true, mode: 0o755 });
}

function regularCopy(src, dst, mode) {
  if (!fs.lstatSync(src).isFile()) throw new Error(`Expected regular file: ${src}`);
  ensureParent(dst);
  fs.copyFileSync(src, dst);
  fs.chmodSync(dst, mode);
}

function regularWrite(file, contents, mode = 0o644) {
  ensureParent(file);
  fs.writeFileSync(file, contents, { mode });
  fs.chmodSync(file, mode);
}

// List exactly the paths that are shared with the DEB package. Never run
// DEBIAN/{pre,post} scripts, and never package unrelated extraction contents.
function normalFiles() {
  return [
    ["/usr/bin/argus-linux", 0o755],
    ["/usr/libexec/argus-rapl-helper", 0o755],
    ["/usr/libexec/argus-privileged-helper", 0o755],
    ...UNIT_NAMES.map((name) => [`/usr/lib/systemd/system/${name}`, 0o644]),
    [`/usr/share/applications/${APP_ID}.desktop`, 0o644],
    [`/usr/share/pixmaps/${APP_ID}.png`, 0o644],
    ...ICON_SIZES.map((size) => [
      `/usr/share/icons/hicolor/${size}x${size}/apps/${APP_ID}.png`, 0o644,
    ]),
    [`/usr/share/icons/hicolor/scalable/apps/${APP_ID}.svg`, 0o644],
    ["/usr/share/doc/argus-linux/copyright", 0o644],
  ];
}

function previewLauncher() {
  // The preview is co-installable, but the normal app must be fully quit
  // before starting it so the existing runtime single-instance lock is free.
  return [
    "#!/bin/sh",
    "set -eu",
    "umask 077",
    'export XDG_CONFIG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}/argus-linux-npu-preview"',
    'export XDG_STATE_HOME="${XDG_STATE_HOME:-$HOME/.local/state}/argus-linux-npu-preview"',
    'export XDG_CACHE_HOME="${XDG_CACHE_HOME:-$HOME/.cache}/argus-linux-npu-preview"',
    "export ARGUS_NO_TRAY=1",
    'exec /usr/libexec/argus-linux-npu-preview/argus-linux --no-tray "$@"',
    "",
  ].join("\n");
}

function previewReadme(commit) {
  return [
    "Argus Linux Intel NPU preview (unofficial test package)",
    `Source commit: ${commit}`,
    "",
    "1. Fully quit any running Argus instance (including the tray).",
    "2. Run argus-linux-npu-preview as your normal user; do not run it with sudo.",
    "3. Open Performance, select the detected Intel NPU, wait for two samples.",
    "4. Compare idle and an actual NPU workload (e.g. OpenVINO inference).",
    "   Record utilization, current/max MHz, allocated memory, device model,",
    "   kernel/driver version, and whether the NPU row appears automatically.",
    "   A zero idle frequency is valid; a first/reset sample may show a dash.",
    "5. Quit the preview before restarting normal Argus.",
    "",
    "The preview has separate configuration, state, and cache paths. It ships",
    "no privileged helpers or services, does not replace normal Argus, and",
    "does not install or enable drivers. Do not use its update/install or",
    "privileged management actions during the test.",
    "Remove it with: sudo dnf remove argus-linux-npu-preview",
    "",
  ].join("\n");
}

function stagePayload(extracted, payload, name, preview) {
  const files = [];
  if (preview) {
    const binary = `/usr/libexec/${name}/argus-linux`;
    regularCopy(path.join(extracted, "usr/bin/argus-linux"), payload + binary, 0o755);
    regularWrite(payload + `/usr/bin/${name}`, previewLauncher(), 0o755);
    regularWrite(payload + `/usr/share/doc/${name}/README.txt`, previewReadme(preview));
    files.push(`%dir /usr/libexec/${name}`, binary, `/usr/bin/${name}`,
      `%dir /usr/share/doc/${name}`, `%doc /usr/share/doc/${name}/README.txt`);
  } else {
    for (const [file, mode] of normalFiles()) {
      regularCopy(extracted + file, payload + file, mode);
      files.push(file.startsWith("/usr/share/doc/") ? `%doc ${file}` : file);
    }
    const alias = extracted + "/usr/bin/argus";
    if (!fs.lstatSync(alias).isSymbolicLink() || fs.readlinkSync(alias) !== "argus-linux") {
      throw new Error("Unexpected argus convenience symlink in DEB");
    }
    fs.symlinkSync("argus-linux", payload + "/usr/bin/argus");
    // Own only this application's private doc directory, not shared icon/unit directories.
    files.push("/usr/bin/argus", "%dir /usr/share/doc/argus-linux");
  }
  const license = `/usr/share/licenses/${name}/LICENSE`;
  regularCopy(path.join(REPO_ROOT, "LICENSE"), payload + license, 0o644);
  const notices = `/usr/share/licenses/${name}/THIRD-PARTY-NOTICES.txt`;
  regularCopy(path.join(REPO_ROOT, "THIRD-PARTY-NOTICES.txt"), payload + notices, 0o644);
  files.push(`%dir /usr/share/licenses/${name}`, `%license ${license}`, `%license ${notices}`);
  return files;
}

function serviceScriptlets() {
  // Mirror the existing DEB lifecycle without enabling services on install.
  // On upgrade, restart only active helpers; disable them only on final erase.
  return `
%post
if [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1; then
    systemctl daemon-reload || true
    for service in argus-rapl.service argus-privileged.service; do
        if systemctl is-active --quiet "$service"; then
            systemctl try-restart "$service" || true
        fi
    done
fi
exit 0

%preun
if [ "$1" -eq 0 ] && [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1; then
    systemctl disable --now argus-rapl.socket || true
    systemctl stop argus-rapl.service || true
    systemctl disable --now argus-privileged.socket || true
    systemctl stop argus-privileged.service || true
fi
exit 0

%postun
if [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1; then
    systemctl daemon-reload || true
fi
exit 0
`;
}

function renderSpec({ name, version, release, preview, files }) {
  return `
%global debug_package %{nil}
%global _build_id_links none
# The prebuilt Rust ELF files are already stripped. Preserve their bytes.
%global __strip /bin/true

Name: ${name}
Version: ${version}
Release: ${release}
Summary: ${preview ? "Argus Intel NPU monitoring preview" : "Modern native Linux system and process monitor"}
License: AGPL-3.0-or-later
URL: https://github.com/davinyue/argus-linux
BuildArch: x86_64
# ELF dependencies are generated by rpmbuild. These libraries may be dlopened.
Requires: libfontconfig.so.1()(64bit)
Requires: libvulkan.so.1()(64bit)
Recommends: libwayland-client.so.0()(64bit)
Recommends: iproute
${preview ? "" : "Recommends: polkit\nRecommends: systemd"}
%description
${preview
    ? "Unofficial Intel NPU test build. Co-installable with Argus; no privileged helpers or services."
    : "Argus is a native GPU-accelerated Linux task manager and system monitor."}

%install
mkdir -p "%{buildroot}"
cp -a "%{_sourcedir}/payload/." "%{buildroot}/"
${preview ? "" : serviceScriptlets()}

%files
%defattr(-,root,root,0755)
${files.join("\n")}
`;
}

function checksums(outDir) {
  const names = fs.readdirSync(outDir)
    .filter((name) => /\.(?:deb|rpm|tar\.gz)$/.test(name))
    .sort();
  const lines = names.map((name) => {
    const digest = createHash("sha256").update(fs.readFileSync(path.join(outDir, name))).digest("hex");
    return `${digest}  ${name}`;
  });
  fs.writeFileSync(path.join(outDir, "SHA256SUMS.txt"), lines.join("\n") + "\n");
}

function mapRpmVersion(debVersion) {
  // Reject rather than silently translating an unrecognized Debian version.
  const match = /^(\d+\.\d+\.\d+)(?:-([0-9A-Za-z]+(?:\.[0-9A-Za-z]+)*))?$/.exec(debVersion);
  if (!match) {
    throw new Error(`Unsupported RPM version mapping: ${debVersion}`);
  }
  return match[2] ? `${match[1]}~${match[2]}` : match[1];
}

function main() {
  const opts = parseArgs(process.argv.slice(2));
  if (debField(opts.deb, "Package") !== NORMAL_NAME || debField(opts.deb, "Architecture") !== "amd64") {
    throw new Error("RPM packaging currently requires an argus-linux amd64 DEB payload");
  }
  const version = mapRpmVersion(debField(opts.deb, "Version"));
  const name = opts.preview ? PREVIEW_NAME : NORMAL_NAME;
  const release = opts.preview ? `0.npu.preview.${opts.preview.slice(0, 12)}` : "1";
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "argus-rpm-"));
  try {
    const extracted = path.join(tmp, "deb-root");
    const payload = path.join(tmp, "payload");
    const specPath = path.join(tmp, "argus-linux.spec");
    fs.mkdirSync(payload, { recursive: true, mode: 0o755 });
    run("dpkg-deb", ["--extract", opts.deb, extracted], { stdio: "inherit" });
    const files = stagePayload(extracted, payload, name, opts.preview);
    fs.writeFileSync(specPath, renderSpec({ name, version, release, preview: opts.preview, files }));
    run("rpmbuild", [
      "-bb", "--target", "x86_64", "--define", "_buildhost argus-build",
      "--define", `_topdir ${tmp}`, "--define", `_sourcedir ${tmp}`,
      "--define", `_rpmdir ${path.join(tmp, "RPMS")}`, specPath,
    ], { stdio: "inherit" });
    const filename = `${name}-${version}-${release}.x86_64.rpm`;
    const built = path.join(tmp, "RPMS", "x86_64", filename);
    const metadata = run("rpm", ["-qp", "--qf", "%{NAME} %{VERSION} %{RELEASE} %{ARCH}", built]).trim();
    if (metadata !== `${name} ${version} ${release} x86_64`) {
      throw new Error(`Unexpected RPM metadata: ${metadata}`);
    }
    fs.mkdirSync(opts.outDir, { recursive: true });
    const output = path.join(opts.outDir, filename);
    fs.copyFileSync(built, output);
    if (opts.checksums) checksums(opts.outDir);
    console.log(`Built: ${output} (${fs.statSync(output).size} bytes)`);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
}

function isCliEntrypoint() {
  if (!process.argv[1]) return false;
  try {
    return fs.realpathSync(process.argv[1]) === fs.realpathSync(fileURLToPath(import.meta.url));
  } catch {
    return path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);
  }
}

export { mapRpmVersion, parseArgs, previewLauncher, regularWrite, renderSpec };

if (isCliEntrypoint()) {
  main();
}
