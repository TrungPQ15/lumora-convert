// Installs the app on Windows from the file people download, opens it, uses it and fails when something does
// not work. The other tests run the code; this one runs the installer.
//
// WebView2 is told to listen on a local port, so the script can read the page and press its buttons.
//
// Usage: node scripts/windows-check.mjs setup.exe|package.msi [picture.png]

import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const NAME = "Lumora Convert";
const PROGRAM = "lumora-convert-app.exe";
const PORT = 9222;

const [installer, picture = "windows-check.png"] = process.argv.slice(2);
assert(installer, "give the path of the installer");

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

async function until(what, seconds, check) {
  const end = Date.now() + seconds * 1000;
  let last;
  while (Date.now() < end) {
    try {
      last = await check();
      if (last) return last;
    } catch (error) {
      last = error.message;
    }
    await sleep(250);
  }
  throw new Error(`${what}: not within ${seconds} seconds (last answer: ${last})`);
}

const powershell = (command) =>
  execFileSync("powershell", ["-NoProfile", "-Command", command], { encoding: "utf8" }).trim();

// The WebView2 processes of the app, with the arguments they were started with.
const browsers = () =>
  powershell(
    `Get-CimInstance Win32_Process -Filter "name='msedgewebview2.exe'" | ForEach-Object { $_.CommandLine } | Where-Object { $_ -like '*com.lumora*' }`,
  );

// Reads the command lines of the browser that people use, not of the web view inside the app.
const visited = () =>
  powershell(`Get-CimInstance Win32_Process -Filter "name='msedge.exe'" | ForEach-Object { $_.CommandLine }`);

function install(file) {
  if (file.toLowerCase().endsWith(".msi")) execFileSync("msiexec", ["/i", file, "/qn", "/norestart"]);
  else execFileSync(file, ["/S"]);
  const places = [process.env.LOCALAPPDATA, process.env.ProgramFiles].map((root) => join(root, NAME, PROGRAM));
  const program = places.find(existsSync);
  assert(program, `installed, but not in ${places.join(" or ")}`);
  return program;
}

async function open(program) {
  const app = spawn(program, [], { stdio: "ignore" });
  const title = await until("the window", 30, () => {
    assert(app.exitCode === null, `the app stopped by itself with code ${app.exitCode}`);
    return powershell(`(Get-Process -Id ${app.pid}).MainWindowTitle`);
  });
  assert.equal(title, NAME);
  return app;
}

// Asks the window to close, as its close button does.
async function close(app) {
  execFileSync("taskkill", ["/PID", String(app.pid)]);
  await until("closing the window", 15, () => app.exitCode !== null);
  // A new window with other arguments cannot join a WebView2 that is still closing.
  await until("closing WebView2", 15, () => browsers() === "");
}

// Answers the file dialog of Windows as a person does: fills in the names and presses the button.
function answerDialog(app, paths) {
  powershell(`
    $ErrorActionPreference = 'Stop'
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
    $element = [System.Windows.Automation.AutomationElement]
    $scope = [System.Windows.Automation.TreeScope]
    function Where-Is($property, $value) { New-Object System.Windows.Automation.PropertyCondition($property, $value) }
    function Find($from, $where, $condition) {
      foreach ($try in 1..60) {
        $found = $from.FindFirst($where, $condition)
        if ($found) { return $found }
        Start-Sleep -Milliseconds 250
      }
      $seen = $element::RootElement.FindAll($scope::Children, [System.Windows.Automation.Condition]::TrueCondition)
      throw "not found among: $(($seen | ForEach-Object { "$($_.Current.ProcessId) $($_.Current.ClassName) '$($_.Current.Name)'" }) -join '; ')"
    }
    $own = Where-Is $element::ProcessIdProperty ${app.pid}
    $kind = Where-Is $element::ClassNameProperty '#32770'
    $dialog = Find $element::RootElement $scope::Children (New-Object System.Windows.Automation.AndCondition($own, $kind))
    $edit = New-Object System.Windows.Automation.AndCondition((Where-Is $element::AutomationIdProperty '1148'), (Where-Is $element::ClassNameProperty 'Edit'))
    $field = Find $dialog $scope::Descendants $edit
    $user32 = Add-Type -PassThru -Name User32 -Namespace Check -MemberDefinition '
      [DllImport("user32.dll", CharSet = CharSet.Unicode)]
      public static extern IntPtr SendMessage(IntPtr window, int message, IntPtr number, string text);
      [DllImport("user32.dll")]
      public static extern bool PostMessage(IntPtr window, int message, IntPtr number, IntPtr more);
      [DllImport("user32.dll")]
      public static extern IntPtr GetDlgItem(IntPtr dialog, int id);
      [DllImport("user32.dll")]
      public static extern bool IsWindow(IntPtr window);'
    $WM_SETTEXT = 0x000C; $BM_CLICK = 0x00F5; $OK = 1
    $box = [IntPtr]$dialog.Current.NativeWindowHandle
    $name = [IntPtr]$field.Current.NativeWindowHandle
    # The dialog overwrites the names when it is still filling itself in, so try until it closes.
    foreach ($try in 1..10) {
      [void]$user32::SendMessage($name, $WM_SETTEXT, 0, '${paths.map((path) => `"${path}"`).join(" ")}')
      [void]$user32::PostMessage($user32::GetDlgItem($box, $OK), $BM_CLICK, 0, 0)
      Start-Sleep -Seconds 1
      if (-not $user32::IsWindow($box)) { exit 0 }
    }
    $parts = $dialog.FindAll($scope::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    throw "the dialog stays open: $(($parts | ForEach-Object { "$($_.Current.AutomationId) $($_.Current.ClassName) '$($_.Current.Name)'" }) -join '; ')"
  `);
}


async function connect() {
  const target = await until("the page", 30, async () => {
    const targets = await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json();
    return targets.find((target) => target.type === "page");
  }).catch((error) => {
    console.log(`WebView2 runs as:\n${browsers()}`);
    throw error;
  });
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((done, fail) => Object.assign(socket, { onopen: done, onerror: fail }));
  const waiting = new Map();
  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data);
    waiting.get(message.id)?.(message);
    waiting.delete(message.id);
  };
  let id = 0;
  const send = async (method, params = {}) => {
    const answer = await new Promise((done) => {
      waiting.set(++id, done);
      socket.send(JSON.stringify({ id, method, params }));
    });
    assert(!answer.error, answer.error?.message);
    return answer.result;
  };
  return {
    // Runs a function inside the page.
    async run(code, ...args) {
      const expression = `(${code})(...${JSON.stringify(args)})`;
      const { result, exceptionDetails } = await send("Runtime.evaluate", {
        expression,
        awaitPromise: true,
        returnByValue: true,
      });
      assert(!exceptionDetails, exceptionDetails?.exception?.description ?? JSON.stringify(result?.value));
      return result.value;
    },
    async photograph(file) {
      writeFileSync(file, Buffer.from((await send("Page.captureScreenshot")).data, "base64"));
    },
  };
}

const text = (page) => page.run(() => document.body.innerText);

// Adds files, picks a format, presses the button and waits for the result.
async function convert(app, page, files, format, merge = false) {
  await page.run(() => document.querySelector(".invitation .button").click());
  answerDialog(app, files);
  await until("the list of files", 15, () =>
    page.run((count) => document.querySelectorAll(".icon-button.remove").length === count, files.length),
  );
  await page.run((format) => document.querySelector(`.tab[data-format="${format}"] input`).click(), format);
  if (merge) await page.run(() => document.querySelector(".bar .check input").click());
  await until("the button", 5, () =>
    page.run((label) => {
      const button = document.querySelector(".bar-end .button.strong");
      if (!button.textContent.trim().startsWith(label) || button.disabled) return false;
      button.click();
      return true;
    }, merge ? "Merge" : "Convert"),
  );
  const result = await until("the result", 60, () =>
    page.run(() => /saved|failed|All in/.test(document.querySelector(".page-foot").innerText) && document.querySelector(".page-foot").innerText),
  );
  assert(!result.includes("failed"), `${result}\n${await text(page)}`);
  await page.photograph(picture);
  await page.run(() => [...document.querySelectorAll(".bar-end .button")].find((b) => b.textContent.trim() === "Start over").click());
  return result;
}

const startsWith = (file, magic) => assert.equal(readFileSync(file).subarray(0, magic.length).toString("latin1"), magic, file);
const digest = (file) => createHash("sha256").update(readFileSync(file)).digest("hex");

async function use(app, page) {
  // Spaces and Vietnamese letters, as in real file names.
  const folder = join(mkdtempSync(join(tmpdir(), "check-")), "Tài liệu của tôi");
  mkdirSync(folder);
  const file = (name) => join(folder, name);
  writeFileSync(file("Báo cáo quý III.md"), "# Báo cáo\n\nDoanh thu tăng **12%**.\n\n| Tháng | Đơn |\n| --- | --- |\n| 9 | 120 |\n");
  writeFileSync(file("Đơn hàng.csv"), "Mã,Khách,Tiền\n1,Lan,120000\n2,Minh,95000\n");
  writeFileSync(file("Trang web.html"), "<h1>Xin chào</h1><p>Một trang web.</p>");
  copyFileSync("src-tauri/icons/128x128.png", file("Ảnh hoá đơn.png"));

  assert.equal(await convert(app, page, [file("Báo cáo quý III.md")], "docx"), "1 saved");
  startsWith(file("Báo cáo quý III.docx"), "PK");
  console.log("Markdown became a Word file.");

  const names = ["Báo cáo quý III.docx", "Đơn hàng.csv", "Trang web.html", "Ảnh hoá đơn.png"];
  const originals = names.map(file);
  const before = originals.map(digest);
  assert.equal(await convert(app, page, originals, "pdf"), "4 saved");
  for (const name of names) startsWith(file(name.replace(/\.\w+$/, ".pdf")), "%PDF-");
  console.log("Word, CSV, a web page and a picture became four PDF files.");

  const merged = await convert(app, page, originals, "pdf", true);
  startsWith(file(merged.replace("All in ", "")), "%PDF-");
  assert.deepEqual(originals.map(digest), before, "an original file changed");
  console.log(`The same files were merged into ${merged.replace("All in ", "")}; the originals did not change.`);

  await page.run(() => document.querySelector(".menu summary").click());
  await page.run(() => document.querySelector(".support .button").click());
  await until("the sponsor page in the browser", 30, () => visited().includes("https://github.com/sponsors/TrungPQ15"));
  console.log("The support button opened the sponsor page in the browser.");
}

const program = install(resolve(installer));
console.log(`Installed: ${program}`);

// First exactly as a user opens it.
await close(await open(program));
console.log("The app opened its window and closed again.");

// The environment variable with the same purpose is ignored for programs that run as administrator, as on CI.
const POLICY = "HKLM\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments";
execFileSync("reg", ["add", POLICY, "/v", PROGRAM, "/d", `--remote-debugging-port=${PORT}`, "/f"]);
const app = await open(program);
try {
  const page = await connect();
  try {
    // A wrong content security policy leaves an empty page in a normal window.
    await until("the interface", 30, async () => (await text(page)).includes("Drop files here"));
    console.log("The interface is shown.");
    await use(app, page);
  } catch (error) {
    await page.photograph(picture);
    throw error;
  }
  await close(app);
} finally {
  app.kill();
  execFileSync("reg", ["delete", POLICY, "/v", PROGRAM, "/f"]);
}
console.log(`${NAME} works on this computer.`);
process.exit(0);
