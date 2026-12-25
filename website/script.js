const out = document.getElementById("term-output");
const form = document.getElementById("term-form");
const input = document.getElementById("term-input");

const files = {
  "readme.txt":
    "Witaj w Blix OS 0.1!\nSystem tekstowy w Rust no_std.\nWpisz 'help' po liste komend.",
  "info.txt":
    "Arch: x86 MBR -> 32-bit flat PM (+ port ARM64)\nFS: BlixFS 16x512 B (LBA 160)\nKernel: Rust no_std",
  "demo.blx":
    "# Skrypt demo Blix OS\nbanner BLIX DEMO\nsysinfo\ncalc (12+8)*3\n",
};

const vars = {};
const history = [];
let histPos = 0;

const COMMANDS = [
  "help", "man", "ls", "cat", "write", "rm", "calc", "base",
  "banner", "sysinfo", "games", "set", "vars", "repeat",
  "ver", "echo", "logo", "clear", "demo.blx",
];

function appendLine(text, cls = "") {
  const div = document.createElement("div");
  if (cls) div.className = cls;
  div.textContent = text;
  out.appendChild(div);
  out.scrollTop = out.scrollHeight;
}

function bootBanner() {
  out.innerHTML = "";
  appendLine("  ____  _ _        ___  ____  ", "t-blue");
  appendLine(" | __ )| (_)_  __ / _ \\/ ___| ", "t-blue");
  appendLine(" |  _ \\| | \\ \\/ /| | | \\___ \\ ", "t-blue");
  appendLine(" | |_) | | |>  < | |_| |___) |", "t-blue");
  appendLine(" |____/|_|_/_/\\_\\ \\___/|____/  v0.1 [Web Demo]", "t-blue");
  appendLine("");
  appendLine("Blix OS uruchomiony (Rust no_std, tryb tekstowy + SVVIEW).", "t-green");
  appendLine("BlixFS: wczytano zapisane pliki z dysku (LBA 160).", "t-cyan");
  appendLine("Tip: Tab = autouzupelnianie, strzalki gora/dol = historia.", "t-muted");
  appendLine("");
}

function expandVars(str) {
  return str.replace(/\$([a-zA-Z0-9_]+)/g, (m, k) => (k in vars ? vars[k] : m));
}

function safeCalc(expr) {
  if (!/^[0-9+\-*/%()\s]+$/.test(expr)) return null;
  try {
    const val = Function(`"use strict"; return (${expr});`)();
    return Number.isFinite(val) ? Math.trunc(val) : null;
  } catch {
    return null;
  }
}

function runCmd(raw, record = true) {
  const line = expandVars(raw.trim());
  if (record) appendLine(`blix> ${raw.trim()}`, "t-green");
  if (!line) return;

  const [cmd, ...rest] = line.split(/\s+/);
  const args = rest.join(" ");

  switch (cmd) {
    case "help":
      appendLine("Blix OS 0.1 - komendy (symulator WWW):", "t-cyan");
      appendLine("  Pliki : ls, cat <plik>, write <plik> <tekst>, rm <plik>");
      appendLine("  Skrypt: set k=v, vars, repeat <n> <cmd>, demo.blx");
      appendLine("  Aplik : calc <wyr>, base <42|0x2A|0b1010>, banner, sysinfo, man");
      appendLine("  Inne  : games, logo, ver, echo, clear");
      break;
    case "man":
      appendLine(
        args
          ? `${args}: wpisz 'help' po pelny opis komendy w systemie.`
          : "uzycie: man <komenda>",
        "t-cyan"
      );
      break;
    case "logo":
      bootBanner();
      break;
    case "clear":
      out.innerHTML = "";
      break;
    case "ver":
      appendLine("Blix OS 0.1 (x86 & ARM64, Rust no_std, BlixFS LBA160, SVVIEW)", "t-green");
      break;
    case "echo":
      appendLine(args);
      break;
    case "ls":
      Object.entries(files).forEach(([k, v]) => appendLine(`${k.padEnd(18, " ")}${v.length} B`));
      appendLine(`Pliki: ${Object.keys(files).length}/16`, "t-muted");
      break;
    case "cat":
      if (!args) appendLine("uzycie: cat <plik>", "t-yellow");
      else if (files[args] !== undefined) appendLine(files[args]);
      else appendLine("blad: nie znaleziono pliku", "t-red");
      break;
    case "write": {
      const sp = args.indexOf(" ");
      if (sp === -1) appendLine("uzycie: write <plik> <tekst>", "t-yellow");
      else {
        const name = args.slice(0, sp).slice(0, 16);
        const text = args.slice(sp + 1);
        files[name] = text;
        appendLine(`Zapisano ${text.length} B.`, "t-green");
      }
      break;
    }
    case "rm":
      if (files[args] !== undefined) {
        delete files[args];
        appendLine("Usunieto.", "t-green");
      } else appendLine("blad: nie znaleziono pliku", "t-red");
      break;
    case "set": {
      const eq = args.indexOf("=");
      if (eq === -1) appendLine("uzycie: set <nazwa>=<wartosc>", "t-yellow");
      else {
        vars[args.slice(0, eq).trim()] = args.slice(eq + 1).trim();
        appendLine("OK.", "t-green");
      }
      break;
    }
    case "vars": {
      const keys = Object.keys(vars);
      if (!keys.length) appendLine("(brak zmiennych)");
      else keys.forEach((k) => appendLine(`${k} = ${vars[k]}`, "t-cyan"));
      break;
    }
    case "repeat": {
      const sp = args.indexOf(" ");
      const cnt = Math.min(20, parseInt(args.slice(0, sp), 10) || 0);
      const sub = sp === -1 ? "" : args.slice(sp + 1);
      if (!cnt || !sub) appendLine("uzycie: repeat <1..20> <komenda>", "t-yellow");
      else for (let i = 0; i < cnt; i++) runCmd(sub, false);
      break;
    }
    case "banner": {
      const t = args || "BLIX OS";
      const bar = "+" + "-".repeat(t.length + 2) + "+";
      appendLine(bar, "t-cyan");
      appendLine(`| ${t} |`, "t-yellow");
      appendLine(bar, "t-cyan");
      break;
    }
    case "calc": {
      const v = safeCalc(args);
      if (v === null) appendLine("blad: niepoprawne wyrazenie", "t-red");
      else appendLine(`= ${v}  (0x${(v >>> 0).toString(16).toUpperCase()})`, "t-green");
      break;
    }
    case "base": {
      if (!args) {
        appendLine("uzycie: base <42|0x2A|0b1010>", "t-yellow");
        break;
      }
      let n;
      if (/^0x[0-9a-f]+$/i.test(args)) n = parseInt(args, 16);
      else if (/^0b[01]+$/i.test(args)) n = parseInt(args.slice(2), 2);
      else if (/^[0-9]+$/.test(args)) n = parseInt(args, 10);
      if (n === undefined || !Number.isFinite(n)) appendLine("blad: niepoprawna liczba", "t-red");
      else appendLine(`DEC: ${n}   HEX: 0x${(n >>> 0).toString(16).toUpperCase()}   BIN: 0b${(n >>> 0).toString(2)}`, "t-cyan");
      break;
    }
    case "sysinfo":
      appendLine("=== BLIX OS 0.1 - INFORMACJE O SYSTEMIE ===", "t-cyan");
      appendLine("  Tryb CPU   : x86 32-bit flat PM / AArch64");
      appendLine("  RAM (BIOS) : 16384 KB wykryto (INT 15h)");
      appendLine("  BlixFS     : LBA 160 (FNV-1a CRC)");
      appendLine("  Gry        : 15 (x86) / 6 (ARM64)");
      break;
    case "games":
      appendLine("Minigierki Blix OS (15 gier, 0 B sterty):", "t-cyan");
      appendLine("  1. snake     6. breakout   11. mines");
      appendLine("  2. pong      7. flappy     12. dodger");
      appendLine("  3. guess     8. maze       13. mathquiz");
      appendLine("  4. ttt       9. hangman    14. memory");
      appendLine("  5. reaction 10. rps        15. catcher");
      break;
    case "demo.blx":
      runCmd("banner BLIX DEMO", false);
      runCmd("sysinfo", false);
      runCmd("calc (12+8)*3", false);
      break;
    default:
      appendLine(`Nieznana komenda: ${cmd} (wpisz 'help')`, "t-red");
  }
}

form.addEventListener("submit", (e) => {
  e.preventDefault();
  const val = input.value;
  if (val.trim()) {
    history.push(val);
    histPos = history.length;
  }
  runCmd(val);
  input.value = "";
});

input.addEventListener("keydown", (e) => {
  if (e.key === "ArrowUp") {
    e.preventDefault();
    if (histPos > 0) {
      histPos--;
      input.value = history[histPos];
    }
  } else if (e.key === "ArrowDown") {
    e.preventDefault();
    if (histPos < history.length - 1) {
      histPos++;
      input.value = history[histPos];
    } else {
      histPos = history.length;
      input.value = "";
    }
  } else if (e.key === "Tab") {
    e.preventDefault();
    const cur = input.value;
    const candidates = [...COMMANDS, ...Object.keys(files)];
    const matches = candidates.filter((c) => c.startsWith(cur) && cur.length > 0);
    if (matches.length === 1) input.value = matches[0];
  }
});

document.querySelectorAll(".chip").forEach((btn) => {
  btn.addEventListener("click", () => {
    runCmd(btn.dataset.cmd);
    input.focus();
  });
});

document.querySelectorAll(".copy-btn").forEach((btn) => {
  btn.addEventListener("click", async () => {
    const el = document.getElementById(btn.dataset.copy);
    if (!el) return;
    const text = el.textContent.trim();
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      const ta = document.createElement("textarea");
      ta.value = text;
      document.body.appendChild(ta);
      ta.select();
      document.execCommand("copy");
      ta.remove();
    }
    const prev = btn.textContent;
    btn.textContent = "Skopiowano!";
    setTimeout(() => (btn.textContent = prev), 1200);
  });
});

bootBanner();
