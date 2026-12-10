// Lukker kun de Open Dock-processer der kører fra dette repos build-output
// (src-tauri/target/...), fordi netop de låser den exe linkeren skal
// overskrive. En installeret kopi (fx under %LocalAppData%) låser ikke
// buildet og får lov at køre videre.

import { execFileSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
// Trailing separator så "targetfoo"-lignende navne ikke rammer ved en fejl.
const targetPrefix = (join(root, "src-tauri", "target") + "\\").toLowerCase();
const IMAGES = ["open-dock.exe", "ossi-dock.exe", "Open Dock.exe"];

function killByImageName() {
  // Fallback hvis processerne ikke kan læses: den gamle adfærd, så buildet
  // ikke står og fejler på en låst exe.
  for (const image of IMAGES) {
    try {
      const out = execFileSync("taskkill", ["/F", "/IM", image], {
        encoding: "utf8",
        stdio: ["ignore", "pipe", "ignore"],
      });
      process.stdout.write(out);
    } catch {
      // Processen kører ikke — det er i orden.
    }
  }
}

if (process.platform === "win32") {
  const filter = IMAGES.map((n) => `Name='${n}'`).join(" OR ");
  const psCmd =
    "[Console]::OutputEncoding=[Text.Encoding]::UTF8; " +
    'Get-CimInstance Win32_Process -Filter "' +
    filter +
    '" | ForEach-Object { "$($_.ProcessId)|$($_.ExecutablePath)" }';

  let rows = null;
  try {
    const out = execFileSync(
      "powershell",
      ["-NoProfile", "-NonInteractive", "-Command", psCmd],
      { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] },
    );
    rows = out
      .split(/\r?\n/)
      .filter(Boolean)
      .map((line) => {
        const sep = line.indexOf("|");
        return { pid: Number(line.slice(0, sep)), path: line.slice(sep + 1) };
      })
      .filter((r) => Number.isInteger(r.pid) && r.pid > 0);
  } catch {
    rows = null;
  }

  if (rows === null) {
    console.warn("Kunne ikke aflæse kørende processer — falder tilbage på at lukke efter image-navn.");
    killByImageName();
  } else {
    const blockers = rows.filter((r) => r.path && r.path.toLowerCase().startsWith(targetPrefix));
    const spared = rows.length - blockers.length;
    for (const { pid, path } of blockers) {
      try {
        execFileSync("taskkill", ["/F", "/PID", String(pid)], {
          stdio: ["ignore", "pipe", "ignore"],
        });
        console.log(`Lukkede ${path} (pid ${pid}) — den låste build-outputtet.`);
      } catch {
        console.warn(`Kunne ikke lukke pid ${pid} (${path}) — buildet kan fejle på en låst exe.`);
      }
    }
    if (blockers.length === 0 && spared > 0) {
      console.log("Open Dock kører uden for build-mappen — den låser ikke buildet og får lov at køre.");
    } else if (spared > 0) {
      console.log(`Lader ${spared} instans${spared === 1 ? "" : "er"} uden for build-mappen køre.`);
    }
  }
} else {
  try {
    execFileSync("pkill", ["-f", "open-dock|ossi-dock"], { stdio: "inherit" });
  } catch {
    // Ingen match — i orden.
  }
}
