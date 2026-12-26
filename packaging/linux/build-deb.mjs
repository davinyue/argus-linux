#!/usr/bin/env node
/**
 * Build Debian (.deb) package and optional portable (.tar.gz) archive for argus-linux.
 * Supports both amd64 (x86_64) and arm64 (aarch64) native Linux builds.
 */
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, "../..");
const PKG_NAME = "argus-linux";
const APP_ID = "dev.argus.taskmanager";
const ICON_SIZES = [16, 24, 32, 48, 64, 256];

function parseArgs(argv) {
  const opts = {
    bin: path.join(REPO_ROOT, "target/release/argus-linux"),
    raplHelper: null,
    privilegedHelper: null,
    arch: null,
    outDir: path.join(REPO_ROOT, "target/debian"),
    version: null,
    tarball: false,
    checksums: false,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--bin") {
      opts.bin = path.resolve(argv[++i]);
    } else if (arg === "--rapl-helper") {
      opts.raplHelper = path.resolve(argv[++i]);
    } else if (arg === "--privileged-helper") {
      opts.privilegedHelper = path.resolve(argv[++i]);
    } else if (arg === "--arch") {
      opts.arch = argv[++i];
    } else if (arg === "--out-dir") {
      opts.outDir = path.resolve(argv[++i]);
    } else if (arg === "--version") {
      opts.version = argv[++i];
    } else if (arg === "--tarball") {
      opts.tarball = true;
    } else if (arg === "--checksums") {
      opts.checksums = true;
    } else if (arg === "--help" || arg === "-h") {
      console.log(
        "Usage: node packaging/linux/build-deb.mjs [--bin <path>] [--rapl-helper <path>] [--privileged-helper <path>] [--arch amd64|arm64] [--out-dir <dir>] [--version <ver>] [--tarball] [--checksums]",
      );
      process.exit(0);
    } else {
      throw new Error(`Unknown argument: ${arg}`);
    }
  }
  if (!opts.raplHelper) {
    opts.raplHelper = path.join(path.dirname(opts.bin), "argus-rapl-helper");
  }
  if (!opts.privilegedHelper) {
    opts.privilegedHelper = path.join(path.dirname(opts.bin), "argus-privileged-helper");
  }
  return opts;
}

function normalizeArch(raw) {
  const value = (raw || detectHostDebArch()).toLowerCase();
  if (value === "amd64" || value === "x86_64" || value === "x64") {
    return { debArch: "amd64", tarArch: "x86_64" };
  }
  if (value === "arm64" || value === "aarch64") {
    return { debArch: "arm64", tarArch: "arm64" };
  }
  throw new Error(`Unsupported Linux architecture: ${raw}`);
}

function detectHostDebArch() {
  try {
    return execFileSync("dpkg", ["--print-architecture"], {
      encoding: "utf8",
    }).trim();
  } catch {
    if (process.arch === "x64") return "amd64";
    if (process.arch === "arm64") return "arm64";
    throw new Error(`Unable to determine Debian arch for host ${process.arch}`);
  }
}

function readCrateVersion() {
  const cargoToml = fs.readFileSync(
    path.join(REPO_ROOT, "crates/argus-linux/Cargo.toml"),
    "utf8",
  );
  const pkgSection = cargoToml.split(/^\[/m).find((s) => s.startsWith("package]"));
  const match = pkgSection?.match(/^\s*version\s*=\s*"([^"]+)"/m);
  if (!match) {
    throw new Error("Failed to read package version from crates/argus-linux/Cargo.toml");
  }
  return match[1];
}

function loadPngIcons(iconsDir, wantedSizes) {
  const found = new Map();
  for (const size of wantedSizes) {
    const iconPath = path.join(iconsDir, `${size}x${size}.png`);
    if (!fs.existsSync(iconPath)) {
      throw new Error(`Missing ${size}x${size} PNG icon: ${iconPath}`);
    }
    found.set(size, iconPath);
  }
  return found;
}

function computeDirSizeKiB(rootDir) {
  let total = 0;
  const walk = (dir) => {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const fullPath = path.join(dir, entry.name);
      if (entry.isDirectory()) {
        walk(fullPath);
      } else if (entry.isFile()) {
        total += fs.statSync(fullPath).size;
      }
    }
  };
  walk(rootDir);
  return Math.max(1, Math.ceil(total / 1024));
}

function computeDepends(binPaths, tempRoot) {
  // Always include dlopen runtime libraries not visible in DT_NEEDED.
  const dlopenDeps = ["libfontconfig1", "libvulkan1"];
  try {
    const fakeDebDir = path.join(tempRoot, "shlibs-probe/debian");
    fs.mkdirSync(fakeDebDir, { recursive: true });
    fs.writeFileSync(
      path.join(fakeDebDir, "control"),
      `Source: ${PKG_NAME}\n\nPackage: ${PKG_NAME}\nArchitecture: any\n`,
      "utf8",
    );
    const output = execFileSync("dpkg-shlibdeps", ["-O", ...binPaths], {
      cwd: path.join(tempRoot, "shlibs-probe"),
      encoding: "utf8",
      stdio: ["ignore", "pipe", "pipe"],
    });
    const match = output.match(/^shlibs:Depends=(.+)$/m);
    if (match) {
      const deps = match[1]
        .split(",")
        .map((item) => item.trim())
        .filter(Boolean);
      for (const extra of dlopenDeps) {
        if (!deps.some((d) => d === extra || d.startsWith(`${extra} `))) {
          deps.push(extra);
        }
      }
      return deps.join(", ");
    }
  } catch (err) {
    console.warn(`[warn] dpkg-shlibdeps unavailable, using fallback Depends (${err.message})`);
  }
  return [
    "libc6 (>= 2.39)",
    "libgcc-s1 (>= 4.2)",
    "libxcb1 (>= 1.12)",
    "libxkbcommon-x11-0 (>= 0.5.0)",
    "libxkbcommon0 (>= 0.5.0)",
    ...dlopenDeps,
  ].join(", ");
}

function renderDesktopEntry() {
  return (
    [
      "[Desktop Entry]",
      "Type=Application",
      "Version=1.5",
      "Name=Argus",
      "GenericName=Task Manager",
      "GenericName[zh_CN]=任务管理器",
      "Comment=Modern native system and process monitor",
      "Comment[zh_CN]=现代原生系统监控与任务管理器",
      "Exec=/usr/bin/argus-linux",
      `Icon=/usr/share/icons/hicolor/256x256/apps/${APP_ID}.png`,
      "Terminal=false",
      "Categories=System;Monitor;",
      `StartupWMClass=${APP_ID}`,
      "StartupNotify=true",
      "Keywords=task manager;process;monitor;cpu;memory;network;connections;services;startup;",
      "Keywords[zh_CN]=任务管理器;进程;监控;性能;服务;启动;连接;网络;",
    ].join("\n") + "\n"
  );
}

function renderCopyright(licensePath) {
  const header =
    "Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/\n" +
    "Upstream-Name: Argus\n" +
    "Source: https://github.com/davinyue/argus-linux\n\n" +
    "Files: *\n" +
    "Copyright: Argus contributors\n" +
    "License: AGPL-3.0-or-later\n" +
    " On Debian systems, the full text of the GNU Affero General Public License\n" +
    " version 3 can be found in `/usr/share/common-licenses/AGPL-3' or below.\n\n";
  const body = fs
    .readFileSync(licensePath, "utf8")
    .split(/\r?\n/)
    .map((line) => (line ? ` ${line}` : " ."))
    .join("\n");
  return `${header}${body}\n`;
}

function sha256File(filePath) {
  const hash = createHash("sha256");
  hash.update(fs.readFileSync(filePath));
  return hash.digest("hex");
}

function main() {
  const opts = parseArgs(process.argv.slice(2));
  if (!fs.existsSync(opts.bin)) {
    throw new Error(`Release binary not found: ${opts.bin}`);
  }
  if (!fs.existsSync(opts.raplHelper)) {
    throw new Error(`RAPL helper binary not found: ${opts.raplHelper}`);
  }
  if (!fs.existsSync(opts.privilegedHelper)) {
    throw new Error(`Privileged helper binary not found: ${opts.privilegedHelper}`);
  }
  const version = opts.version || readCrateVersion();
  const { debArch, tarArch } = normalizeArch(opts.arch);
  const iconsDir = path.join(REPO_ROOT, "resources/icons");
  const svgPath = path.join(iconsDir, "logo-48.svg");
  const licensePath = path.join(REPO_ROOT, "LICENSE");
  const systemdSrcDir = path.join(REPO_ROOT, "packaging/linux/systemd");
  const raplSocketUnitSrc = path.join(systemdSrcDir, "argus-rapl.socket");
  const raplServiceUnitSrc = path.join(systemdSrcDir, "argus-rapl.service");
  const privSocketUnitSrc = path.join(systemdSrcDir, "argus-privileged.socket");
  const privServiceUnitSrc = path.join(systemdSrcDir, "argus-privileged.service");
  for (const unitFile of [
    raplSocketUnitSrc,
    raplServiceUnitSrc,
    privSocketUnitSrc,
    privServiceUnitSrc,
  ]) {
    if (!fs.existsSync(unitFile)) {
      throw new Error(`Missing systemd unit file: ${unitFile}`);
    }
  }

  fs.mkdirSync(opts.outDir, { recursive: true });
  const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "argus-linux-pkg-"));

  try {
    const stage = path.join(tempRoot, `${PKG_NAME}_${version}_${debArch}`);
    const debianDir = path.join(stage, "DEBIAN");
    const usrBin = path.join(stage, "usr/bin");
    const usrLibexec = path.join(stage, "usr/libexec");
    const usrSystemd = path.join(stage, "usr/lib/systemd/system");
    const usrApps = path.join(stage, "usr/share/applications");
    const usrDoc = path.join(stage, "usr/share/doc", PKG_NAME);
    const usrPixmaps = path.join(stage, "usr/share/pixmaps");
    const iconsRoot = path.join(stage, "usr/share/icons/hicolor");

    for (const dir of [
      debianDir,
      usrBin,
      usrLibexec,
      usrSystemd,
      usrApps,
      usrDoc,
      usrPixmaps,
    ]) {
      fs.mkdirSync(dir, { recursive: true, mode: 0o755 });
    }

    // 1. Main binary, convenience symlink, helper binaries, and systemd socket units
    const binDst = path.join(usrBin, "argus-linux");
    fs.copyFileSync(opts.bin, binDst);
    fs.chmodSync(binDst, 0o755);
    fs.symlinkSync("argus-linux", path.join(usrBin, "argus"));

    for (const [src, dstName] of [
      [opts.raplHelper, "argus-rapl-helper"],
      [opts.privilegedHelper, "argus-privileged-helper"],
    ]) {
      const helperDst = path.join(usrLibexec, dstName);
      fs.copyFileSync(src, helperDst);
      fs.chmodSync(helperDst, 0o755);
    }

    for (const [src, dstName] of [
      [raplSocketUnitSrc, "argus-rapl.socket"],
      [raplServiceUnitSrc, "argus-rapl.service"],
      [privSocketUnitSrc, "argus-privileged.socket"],
      [privServiceUnitSrc, "argus-privileged.service"],
    ]) {
      const unitDst = path.join(usrSystemd, dstName);
      fs.copyFileSync(src, unitDst);
      fs.chmodSync(unitDst, 0o644);
    }

    // 2. Multi-resolution PNG icons, pixmaps fallback, and scalable SVG
    const icons = loadPngIcons(iconsDir, ICON_SIZES);
    for (const size of ICON_SIZES) {
      const iconDir = path.join(iconsRoot, `${size}x${size}`, "apps");
      fs.mkdirSync(iconDir, { recursive: true, mode: 0o755 });
      const iconFile = path.join(iconDir, `${APP_ID}.png`);
      fs.copyFileSync(icons.get(size), iconFile);
      fs.chmodSync(iconFile, 0o644);
    }
    const pixmapFile = path.join(usrPixmaps, `${APP_ID}.png`);
    fs.copyFileSync(icons.get(64), pixmapFile);
    fs.chmodSync(pixmapFile, 0o644);

    const svgDir = path.join(iconsRoot, "scalable/apps");
    fs.mkdirSync(svgDir, { recursive: true, mode: 0o755 });
    const svgDst = path.join(svgDir, `${APP_ID}.svg`);
    fs.copyFileSync(svgPath, svgDst);
    fs.chmodSync(svgDst, 0o644);

    // 3. Desktop entry (validated with desktop-file-validate)
    const desktopFile = path.join(usrApps, `${APP_ID}.desktop`);
    fs.writeFileSync(desktopFile, renderDesktopEntry(), "utf8");
    fs.chmodSync(desktopFile, 0o644);
    execFileSync("desktop-file-validate", [desktopFile], { stdio: "inherit" });

    // 4. Copyright
    const copyrightFile = path.join(usrDoc, "copyright");
    fs.writeFileSync(copyrightFile, renderCopyright(licensePath), "utf8");
    fs.chmodSync(copyrightFile, 0o644);

    // 5. DEBIAN/control and maintainer scripts
    const depends = computeDepends(
      [opts.bin, opts.raplHelper, opts.privilegedHelper],
      tempRoot,
    );
    const installedSize = computeDirSizeKiB(stage);
    const controlText =
      [
        `Package: ${PKG_NAME}`,
        `Version: ${version}`,
        "Section: utils",
        "Priority: optional",
        `Architecture: ${debArch}`,
        `Installed-Size: ${installedSize}`,
        "Maintainer: Argus Linux Maintainers <noreply@github.com>",
        "Homepage: https://github.com/davinyue/argus-linux",
        `Depends: ${depends}`,
        "Recommends: iproute2, pkexec | policykit-1, libwayland-client0, systemd",
        "Description: Modern native Linux system and process monitor",
        " Argus is a fast, native GPU-accelerated task manager and system monitor",
        " featuring process management, real-time CPU/memory/disk/network/GPU",
        " performance views, systemd service management, startup management,",
        " network connection management, and system tray persistence.",
      ].join("\n") + "\n";
    const controlFile = path.join(debianDir, "control");
    fs.writeFileSync(controlFile, controlText, "utf8");
    fs.chmodSync(controlFile, 0o644);

    const postinstScript =
      [
        "#!/bin/sh",
        "set -e",
        "if command -v update-desktop-database >/dev/null 2>&1; then",
        "    update-desktop-database -q /usr/share/applications || true",
        "fi",
        "touch -c /usr/share/icons/hicolor || true",
        "if command -v gtk-update-icon-cache >/dev/null 2>&1; then",
        "    gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true",
        "fi",
        "if [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1; then",
        "    systemctl daemon-reload || true",
        "    if systemctl is-active --quiet argus-rapl.service; then",
        "        systemctl try-restart argus-rapl.service || true",
        "    fi",
        "    if systemctl is-active --quiet argus-privileged.service; then",
        "        systemctl try-restart argus-privileged.service || true",
        "    fi",
        "fi",
        "exit 0",
      ].join("\n") + "\n";
    const prermScript =
      [
        "#!/bin/sh",
        "set -e",
        'case "$1" in',
        "    remove|deconfigure)",
        "        if [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1; then",
        "            systemctl disable --now argus-rapl.socket || true",
        "            systemctl stop argus-rapl.service || true",
        "            systemctl disable --now argus-privileged.socket || true",
        "            systemctl stop argus-privileged.service || true",
        "        fi",
        "        ;;",
        "esac",
        "exit 0",
      ].join("\n") + "\n";
    const postrmScript =
      [
        "#!/bin/sh",
        "set -e",
        'case "$1" in',
        "    purge)",
        '        if [ -f /etc/argus-linux/privileged.conf ] && [ ! -L /etc/argus-linux/privileged.conf ] && grep -qF "# Argus Privileged Service Config" /etc/argus-linux/privileged.conf 2>/dev/null; then',
        "            rm -f /etc/argus-linux/privileged.conf || true",
        "        fi",
        "        if [ -d /etc/argus-linux ] && [ ! -L /etc/argus-linux ]; then",
        "            rmdir /etc/argus-linux 2>/dev/null || true",
        "        fi",
        "        ;;",
        "esac",
        "if command -v update-desktop-database >/dev/null 2>&1; then",
        "    update-desktop-database -q /usr/share/applications || true",
        "fi",
        "touch -c /usr/share/icons/hicolor || true",
        "if command -v gtk-update-icon-cache >/dev/null 2>&1; then",
        "    gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true",
        "fi",
        "if [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1; then",
        "    systemctl daemon-reload || true",
        "fi",
        "exit 0",
      ].join("\n") + "\n";
    for (const [scriptName, scriptBody] of [
      ["postinst", postinstScript],
      ["prerm", prermScript],
      ["postrm", postrmScript],
    ]) {
      const scriptPath = path.join(debianDir, scriptName);
      fs.writeFileSync(scriptPath, scriptBody, "utf8");
      fs.chmodSync(scriptPath, 0o755);
    }

    // 6. Build .deb
    const debPath = path.join(opts.outDir, `${PKG_NAME}_${version}_${debArch}.deb`);
    execFileSync("dpkg-deb", ["--root-owner-group", "--build", stage, debPath], {
      stdio: "inherit",
    });
    const produced = [debPath];

    // 7. Optional portable tarball for non-Debian distributions
    if (opts.tarball) {
      const tarBase = `${PKG_NAME}-${version}-linux-${tarArch}`;
      const tarStage = path.join(tempRoot, tarBase);
      fs.mkdirSync(tarStage, { recursive: true, mode: 0o755 });
      fs.cpSync(path.join(stage, "usr/bin"), path.join(tarStage, "bin"), {
        recursive: true,
        verbatimSymlinks: true,
      });
      fs.cpSync(path.join(stage, "usr/libexec"), path.join(tarStage, "libexec"), {
        recursive: true,
        verbatimSymlinks: true,
      });
      fs.cpSync(path.join(stage, "usr/share"), path.join(tarStage, "share"), {
        recursive: true,
        verbatimSymlinks: true,
      });
      fs.cpSync(systemdSrcDir, path.join(tarStage, "share/argus-linux/systemd"), {
        recursive: true,
        verbatimSymlinks: true,
      });
      fs.copyFileSync(licensePath, path.join(tarStage, "LICENSE"));
      fs.chmodSync(path.join(tarStage, "LICENSE"), 0o644);

      const tarPath = path.join(opts.outDir, `${tarBase}.tar.gz`);
      execFileSync(
        "tar",
        ["--owner=0", "--group=0", "-czf", tarPath, "-C", tempRoot, tarBase],
        { stdio: "inherit" },
      );
      produced.push(tarPath);
    }

    // 8. Optional SHA256SUMS.txt
    if (opts.checksums) {
      const lines = produced
        .map((filePath) => `${sha256File(filePath)}  ${path.basename(filePath)}`)
        .sort();
      fs.writeFileSync(
        path.join(opts.outDir, "SHA256SUMS.txt"),
        `${lines.join("\n")}\n`,
        "utf8",
      );
    }

    for (const filePath of produced) {
      const size = fs.statSync(filePath).size;
      console.log(`Built: ${filePath} (${size} bytes)`);
    }
  } finally {
    fs.rmSync(tempRoot, { recursive: true, force: true });
  }
}

main();
