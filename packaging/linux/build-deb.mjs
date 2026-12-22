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
const PNG_MAGIC = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

function parseArgs(argv) {
  const opts = {
    bin: path.join(REPO_ROOT, "target/release/argus-linux"),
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
        "Usage: node packaging/linux/build-deb.mjs [--bin <path>] [--arch amd64|arm64] [--out-dir <dir>] [--version <ver>] [--tarball] [--checksums]",
      );
      process.exit(0);
    } else {
      throw new Error(`Unknown argument: ${arg}`);
    }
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

function extractIcoPngs(icoPath, wantedSizes) {
  const data = fs.readFileSync(icoPath);
  if (data.length < 6) {
    throw new Error(`Invalid ICO file (too short): ${icoPath}`);
  }
  const type = data.readUInt16LE(2);
  const count = data.readUInt16LE(4);
  if (type !== 1) {
    throw new Error(`Unexpected ICO type ${type} in ${icoPath}`);
  }
  const found = new Map();
  const wanted = new Set(wantedSizes);
  for (let i = 0; i < count; i += 1) {
    const entryOffset = 6 + i * 16;
    const rawW = data.readUInt8(entryOffset);
    const rawH = data.readUInt8(entryOffset + 1);
    const size = data.readUInt32LE(entryOffset + 8);
    const offset = data.readUInt32LE(entryOffset + 12);
    const width = rawW === 0 ? 256 : rawW;
    const height = rawH === 0 ? 256 : rawH;
    if (width === height && wanted.has(width)) {
      const frame = data.subarray(offset, offset + size);
      if (!frame.subarray(0, 8).equals(PNG_MAGIC)) {
        throw new Error(`ICO frame ${width}x${height} is not PNG-encoded`);
      }
      found.set(width, frame);
    }
  }
  for (const size of wantedSizes) {
    if (!found.has(size)) {
      throw new Error(`Missing ${size}x${size} PNG frame in ${icoPath}`);
    }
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

function computeDepends(binPath, tempRoot) {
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
    const output = execFileSync("dpkg-shlibdeps", ["-O", binPath], {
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
  const version = opts.version || readCrateVersion();
  const { debArch, tarArch } = normalizeArch(opts.arch);
  const icoPath = path.join(REPO_ROOT, "resources/icons/icon.ico");
  const svgPath = path.join(REPO_ROOT, "resources/icons/logo-48.svg");
  const licensePath = path.join(REPO_ROOT, "LICENSE");

  fs.mkdirSync(opts.outDir, { recursive: true });
  const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "argus-linux-pkg-"));

  try {
    const stage = path.join(tempRoot, `${PKG_NAME}_${version}_${debArch}`);
    const debianDir = path.join(stage, "DEBIAN");
    const usrBin = path.join(stage, "usr/bin");
    const usrApps = path.join(stage, "usr/share/applications");
    const usrDoc = path.join(stage, "usr/share/doc", PKG_NAME);
    const usrPixmaps = path.join(stage, "usr/share/pixmaps");
    const iconsRoot = path.join(stage, "usr/share/icons/hicolor");

    for (const dir of [debianDir, usrBin, usrApps, usrDoc, usrPixmaps]) {
      fs.mkdirSync(dir, { recursive: true, mode: 0o755 });
    }

    // 1. Binary and convenience symlink
    const binDst = path.join(usrBin, "argus-linux");
    fs.copyFileSync(opts.bin, binDst);
    fs.chmodSync(binDst, 0o755);
    fs.symlinkSync("argus-linux", path.join(usrBin, "argus"));

    // 2. Multi-resolution PNG icons, pixmaps fallback, and scalable SVG
    const icons = extractIcoPngs(icoPath, ICON_SIZES);
    for (const size of ICON_SIZES) {
      const iconDir = path.join(iconsRoot, `${size}x${size}`, "apps");
      fs.mkdirSync(iconDir, { recursive: true, mode: 0o755 });
      const iconFile = path.join(iconDir, `${APP_ID}.png`);
      fs.writeFileSync(iconFile, icons.get(size));
      fs.chmodSync(iconFile, 0o644);
    }
    const pixmapFile = path.join(usrPixmaps, `${APP_ID}.png`);
    fs.writeFileSync(pixmapFile, icons.get(64));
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
    const depends = computeDepends(opts.bin, tempRoot);
    const installedSize = computeDirSizeKiB(stage);
    const controlText =
      [
        `Package: ${PKG_NAME}`,
        `Version: ${version}`,
        "Section: utils",
        "Priority: optional",
        `Architecture: ${debArch}`,
        `Installed-Size: ${installedSize}`,
        "Maintainer: Argus Linux Maintainers <argus@argustask.com>",
        "Homepage: https://argustask.com",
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

    const maintainerScript =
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
        "exit 0",
      ].join("\n") + "\n";
    for (const scriptName of ["postinst", "postrm"]) {
      const scriptPath = path.join(debianDir, scriptName);
      fs.writeFileSync(scriptPath, maintainerScript, "utf8");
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
      fs.cpSync(path.join(stage, "usr/share"), path.join(tarStage, "share"), {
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
