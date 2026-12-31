const assert = require("node:assert/strict");
const { spawn } = require("node:child_process");
const { mkdir } = require("node:fs/promises");
const { resolve } = require("node:path");
const { chromium } = require(process.env.PLAYWRIGHT_MODULE || "playwright");

const binary = resolve(process.env.CHESS_BIN || "target/release/chess");
const proofs = "work/proofs";
const square = (page, name) => page.locator(`[data-square="${name}"]`);

async function session(args) {
  const child = spawn(binary, ["web", "--port", "0", ...args], {
    stdio: ["ignore", "pipe", "inherit"],
  });
  try {
    const url = await new Promise((resolve, reject) => {
      const timeout = setTimeout(
        () => reject(new Error("Web server did not start")),
        8000,
      );
      child.on("error", reject);
      child.on("exit", (code) =>
        reject(new Error(`Web server exited ${code}`)),
      );
      child.stdout.on("data", (chunk) => {
        const match = /http:\/\/127\.0\.0\.1:\d+/.exec(chunk.toString());
        if (match) {
          clearTimeout(timeout);
          resolve(match[0]);
        }
      });
    });
    return { url, close: () => child.kill() };
  } catch (error) {
    child.kill();
    throw error;
  }
}

async function start(page, url, errors) {
  page.on("pageerror", (error) => errors.push(error.message));
  page.setDefaultTimeout(8000);
  await page.goto(url);
  await square(page, "e2").locator("svg").waitFor();
  await page.evaluate(() => document.fonts.ready);
}

async function hasPiece(page, name, piece) {
  await page.waitForFunction(
    ([name, piece]) =>
      document.querySelector(`[data-square="${name}"]`).dataset.piece === piece,
    [name, piece],
  );
}

async function selectAndMove(page, from, to) {
  await square(page, from).click();
  await square(page, to).click();
}

async function assertIdleBoard(page, clockRunning = false) {
  let polls = 0;
  const countPoll = (response) => {
    if (response.ok() && new URL(response.url()).pathname === "/api/state")
      polls++;
  };
  page.on("response", countPoll);
  try {
    const result = await page.evaluate(async () => {
      const options = {
        attributes: true,
        childList: true,
        characterData: true,
        subtree: true,
      };
      let mutations = 0;
      const observer = new MutationObserver((records) => {
        mutations += records.length;
      });
      observer.observe(document.querySelector(".board-shell"), options);
      observer.observe(document.querySelector("#history"), options);
      const clock = document.querySelector(".clock.active");
      const before = clock.textContent;
      await new Promise((resolve) => setTimeout(resolve, 5000));
      mutations += observer.takeRecords().length;
      observer.disconnect();
      return { mutations, before, after: clock.textContent };
    });
    assert.ok(
      polls >= 5,
      `Expected ongoing state polling, got ${polls} responses`,
    );
    assert.equal(result.mutations, 0, "Board and history must remain untouched");
    if (clockRunning) assert.notEqual(result.before, result.after);
    else assert.equal(result.before, result.after);
    console.log(
      `5 s idle: ${result.mutations} board/history DOM mutations, ${polls} polls, clock ${result.before} → ${result.after}.`,
    );
  } finally {
    page.off("response", countPoll);
  }
}

async function importText(page, format, text) {
  await page.locator("#notation").click();
  await page.locator("#format").selectOption(format);
  await page.locator("#notation-text").fill(text);
  await page.locator("#import").click();
}

async function run() {
  await mkdir(proofs, { recursive: true });
  const browser = await chromium.launch({
    executablePath: process.env.CHROMIUM_PATH || undefined,
  });
  const errors = [];
  let local, native, external;
  try {
    local = await session(["--vs", "human", "--time", "10+2"]);
    const page = await browser.newPage({
      viewport: { width: 1440, height: 1000 },
      reducedMotion: "reduce",
    });
    await start(page, local.url, errors);
    await assertIdleBoard(page);

    await square(page, "e2").click();
    assert.match(await square(page, "e4").getAttribute("class"), /target/);
    await square(page, "e4").click();
    await hasPiece(page, "e4", "P");
    const from = await square(page, "d7").boundingBox();
    const to = await square(page, "d5").boundingBox();
    await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
    await page.mouse.down();
    await page.mouse.move(to.x + to.width / 2, to.y + to.height / 2, {
      steps: 10,
    });
    await page.mouse.up();
    await hasPiece(page, "d5", "p");
    await selectAndMove(page, "e4", "d5");
    await hasPiece(page, "d5", "P");
    await square(page, "g8").press("Enter");
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("ArrowLeft");
    await page.keyboard.press("Space");
    await hasPiece(page, "f6", "n");

    await page.getByRole("button", { name: "Previous position" }).click();
    await hasPiece(page, "g8", "n");
    await page.getByRole("button", { name: "Live position" }).click();
    await hasPiece(page, "f6", "n");
    await page.getByRole("button", { name: "Flip board" }).click();
    assert.equal(
      await page.locator(".square").first().getAttribute("data-square"),
      "h1",
    );
    await page.getByRole("button", { name: "Flip board" }).click();
    await page.locator("#analyze").click();
    await page.waitForFunction(
      () =>
        document.querySelector("#overlay path") &&
        /Vendetta/.test(document.querySelector("#telemetry").textContent),
    );
    await assertIdleBoard(page, true);
    await page.screenshot({
      path: `${proofs}/chromium-desktop.png`,
      fullPage: true,
    });

    await page.locator("#notation").click();
    await page.locator("#format").selectOption("PGN");
    await page.waitForFunction(() =>
      document.querySelector("#notation-text").value.includes("exd5 Nf6"),
    );
    const pgn = await page.locator("#notation-text").inputValue();
    const download = page.waitForEvent("download");
    await page.locator("#download").click();
    assert.equal((await download).suggestedFilename(), "chess.pgn");
    await page.getByRole("button", { name: "Close", exact: true }).click();
    await page.locator("#new").click();
    await hasPiece(page, "e2", "P");
    await importText(page, "PGN", pgn);
    await page.locator("#exchange").waitFor({ state: "hidden" });
    await hasPiece(page, "f6", "n");
    await page.locator("#undo").click();
    await hasPiece(page, "g8", "n");

    await importText(page, "FEN", "7k/8/8/8/8/8/8/KR6 w - - 0 1");
    await page.locator("#exchange").waitFor({ state: "hidden" });
    await selectAndMove(page, "b1", "h1");
    await page.getByText("Black to move · Check").waitFor();
    assert.match(await square(page, "h8").getAttribute("class"), /check/);

    await importText(page, "FEN", "7k/8/8/8/8/8/8/KR6 w - - 99 1");
    await page.locator("#exchange").waitFor({ state: "hidden" });
    await page.locator("#claim").click();
    await selectAndMove(page, "b1", "b2");
    await page.getByText("1/2-1/2 · Fifty-move rule").waitFor();
    await hasPiece(page, "b1", "R");

    await importText(page, "FEN", "not a position");
    await page.locator("#exchange-error").waitFor({ state: "visible" });
    assert.match(await page.locator("#exchange-error").textContent(), /FEN/);
    await page.locator("#notation-text").fill("7k/P7/8/8/8/8/8/7K w - - 0 1");
    await page.locator("#import").click();
    await page.locator("#exchange").waitFor({ state: "hidden" });
    await selectAndMove(page, "a7", "a8");
    await page.getByRole("button", { name: "Promote to knight" }).click();
    await hasPiece(page, "a8", "N");
    await page.getByText("1/2-1/2 · Insufficient material").waitFor();

    const mobile = await browser.newPage({
      viewport: { width: 390, height: 844 },
      isMobile: true,
      hasTouch: true,
      deviceScaleFactor: 2,
      reducedMotion: "reduce",
    });
    mobile.on("pageerror", (error) => errors.push(error.message));
    mobile.setDefaultTimeout(8000);
    await mobile.goto(local.url);
    await square(mobile, "a8").locator("svg").waitFor();
    await mobile.locator("#new").tap();
    await hasPiece(mobile, "e2", "P");
    await square(mobile, "d2").tap();
    await square(mobile, "d4").tap();
    await hasPiece(mobile, "d4", "P");
    await square(mobile, "g8").tap();
    assert.equal(
      await mobile.evaluate(() => document.documentElement.scrollWidth),
      390,
    );
    await mobile.getByRole("button", { name: "Toggle light theme" }).tap();
    assert.equal(
      await mobile.locator("html").getAttribute("data-theme"),
      "light",
    );
    await mobile.screenshot({
      path: `${proofs}/chromium-mobile.png`,
      fullPage: true,
    });

    native = await session([
      "--vs",
      "computer",
      "--time",
      "off",
      "--elo",
      "2200",
    ]);
    const engine = await browser.newPage({
      viewport: { width: 1280, height: 900 },
    });
    await start(engine, native.url, errors);
    await selectAndMove(engine, "e2", "e4");
    await hasPiece(engine, "e4", "P");
    await selectAndMove(engine, "g1", "f3");
    await hasPiece(engine, "f3", "N");
    await engine.getByRole("button", { name: "2 White Nf3" }).waitFor();
    if (process.env.CHESS_UCI) {
      external = await session([
        "--vs",
        "computer",
        "--time",
        "off",
        "--uci",
        process.env.CHESS_UCI,
      ]);
      const uci = await browser.newPage();
      await start(uci, external.url, errors);
      await selectAndMove(uci, "e2", "e4");
      await uci.waitForFunction(() =>
        /UCI · Depth [1-9]/.test(
          document.querySelector("#telemetry").textContent,
        ),
      );
      await uci.waitForFunction(
        () => document.querySelectorAll(".move-row button").length === 2,
      );
      console.log(
        "External UCI: handshake, Stockfish reply, and search telemetry passed.",
      );
    }
    assert.deepEqual(errors, []);
    console.log(
      `Chromium ${browser.version()}: click, drag, keyboard, review, flip, analysis, PGN/FEN, validation, check, draw claim, promotion, mobile touch/theme, and native-engine premove passed.`,
    );
  } finally {
    local?.close();
    native?.close();
    external?.close();
    await browser.close();
  }
}

run().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
