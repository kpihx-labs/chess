import {showPiDialog} from "./pi-shell.js";
import { section, select, slider, toggle, transfer } from "./settings.js";
import { themeControl } from "./theme.js";
import { configureControls } from "./controls.js";

const $ = (id) => document.getElementById(id);
const svgNS = "http://www.w3.org/2000/svg";
const files = "abcdefgh";
const names = {
  p: "pawn",
  n: "knight",
  b: "bishop",
  r: "rook",
  q: "queen",
  k: "king",
};

// The same silhouettes are used on the board, in player marks and in promotion.
const silhouettes = {
  p: "M50 18a13 13 0 0 1 7 24c6 4 8 11 8 18l7 7v9H28v-9l7-7c0-7 2-14 8-18a13 13 0 0 1 7-24Z",
  n: "M27 72c2-13 9-21 22-29l-16 5-10-10 21-21 1-10 10 10c17 3 24 16 24 32v23Z",
  b: "M50 13a5 5 0 1 0 0 10 5 5 0 0 0 0-10Zm-3 12c-13 10-18 17-17 25 0 7 5 10 10 12l-9 10h38l-9-10c6-2 10-6 10-12 0-8-7-16-16-24l-8 20-5-3 8-18Z",
  r: "M24 19h11v11h10V19h10v11h10V19h11v22L65 50l2 15 7 7H26l7-7 2-15-11-9Z",
  q: "M18 29a5 5 0 1 1 8 4l12 15 8-24a6 6 0 1 1 8 0l8 24 12-15a5 5 0 1 1 5 2l-9 30-4 7H34l-4-7-9-30a5 5 0 0 1-3-6Z",
  k: "M47 9h6v9h9v6h-9v10h-6V24h-9v-6h9Zm3 28c10-15 26-10 28 1 2 10-6 20-12 26l3 8H31l3-8c-6-6-14-16-12-26 2-11 18-16 28-1Z",
};
const details = {
  p: "M36 58h28",
  n: "M32 37l13-8m18 40c7-17 7-31-1-42",
  b: "M33 53c7 5 27 5 34 0",
  r: "M30 43h40m-34 9h28",
  q: "M32 63c11-4 25-4 36 0",
  k: "M32 62c12-4 24-4 36 0m-18-22v12",
};

function svgNode(tag, attrs = {}) {
  const node = document.createElementNS(svgNS, tag);
  for (const [name, value] of Object.entries(attrs))
    node.setAttribute(name, value);
  return node;
}

function pieceSvg(piece) {
  const kind = piece.toLowerCase();
  const white = piece !== kind;
  const svg = svgNode("svg", {
    viewBox: "0 0 100 100",
    class: "piece",
    "aria-hidden": "true",
  });
  const fill = white ? "#f5ead5" : "#2b2526";
  const stroke = white ? "#46342a" : "#171416";
  const line = white ? "#9a795d" : "#a79283";
  svg.append(
    svgNode("path", {
      d: silhouettes[kind],
      fill,
      stroke,
      "stroke-width": 3,
      "stroke-linecap": "round",
      "stroke-linejoin": "round",
    }),
    svgNode("path", {
      d: "M31 70h38l7 8v7H24v-7Z",
      fill,
      stroke,
      "stroke-width": 3,
      "stroke-linejoin": "round",
    }),
    svgNode("path", {
      d: "M29 79h42 " + details[kind],
      fill: "none",
      stroke: line,
      "stroke-width": 2,
      "stroke-linecap": "round",
    }),
  );
  if (kind === "n")
    svg.append(
      svgNode("circle", {
        cx: 49,
        cy: 30,
        r: 2.6,
        fill: stroke === "#171416" ? line : stroke,
      }),
    );
  return svg;
}

const squares = Array.from({ length: 64 }, () => {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "square";
  button.tabIndex = -1;
  $("board").append(button);
  return button;
});

let state, config;
let selected = null,
  review = null,
  flipped = false,
  focusIndex = 0,
  intendedClaim = false;
let drag = null,
  ignoreClick = false,
  busy = false,
  epoch = 0,
  loaded = false;
let paintedFen, paintedFlip, renderedHistory;
let renderedBoard, renderedView;
let sheetQuote = 0;
const reduceMotion = matchMedia("(prefers-reduced-motion: reduce)");

function label(square) {
  return files[square % 8] + (1 + Math.floor(square / 8));
}
function boardSquare(index) {
  return flipped
    ? 8 * Math.floor(index / 8) + 7 - (index % 8)
    : 8 * (7 - Math.floor(index / 8)) + (index % 8);
}
function visualIndex(square) {
  return flipped
    ? 8 * Math.floor(square / 8) + 7 - (square % 8)
    : 8 * (7 - Math.floor(square / 8)) + (square % 8);
}
function own(piece, white) {
  return !!piece && (piece === piece.toUpperCase()) === white;
}
function humanTurn() {
  return state.human_white === null || state.human_white === state.white;
}
function canPremove() {
  return state.settings.premoves && !humanTurn() && !state.status && review === null;
}
function clock(ms) {
  const seconds = Math.ceil(ms / 1000);
  return [Math.floor(seconds / 60), seconds % 60]
    .map((part) => String(part).padStart(2, "0"))
    .join(":");
}

async function request(path, options) {
  const response = await fetch(path, options);
  if (!response.ok) {
    const data = await response.json().catch(() => ({}));
    throw new Error(data.error || "Chess server unavailable");
  }
  return response;
}
async function loadState() {
  const ticket = epoch;
  const data = await (
    await request("/api/state" + (review === null ? "" : "?ply=" + review))
  ).json();
  if (ticket !== epoch || busy) return;
  if (state && data.revision !== state.revision) {
    selected = null;
    intendedClaim = false;
  }
  if (!loaded) flipped = data.human_white === false;
  loaded = true;
  state = data;
  render();
}
async function change(action, options = {}, keepReview = false) {
  if (busy || !state) return false;
  busy = true;
  epoch++;
  showError("");
  try {
    const response = await request("/api/change", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ revision: state.revision, action, ...options }),
    });
    const data = await response.json();
    if (!keepReview) review = null;
    if (review === null) state = data;
    if (["restart", "configure", "import_fen", "import_pgn"].includes(action))
      flipped = state.human_white === false;
    selected = null;
    intendedClaim = false;
    return true;
  } catch (error) {
    showError(error.message);
    return false;
  } finally {
    busy = false;
    epoch++;
    if (review === null) render();
    else loadState().catch((error) => showError(error.message));
  }
}

function showError(message) {
  const node = $($("setup").open ? "setup-error" : $("exchange").open ? "exchange-error" : "message");
  node.textContent = message;
  node.hidden = !message;
}
function paintBoardArt() {
  const art = $("board-art");
  const fragment = document.createDocumentFragment();
  for (let i = 0; i < 64; i++) {
    const x = i % 8,
      y = Math.floor(i / 8),
      light = (x + y) % 2 === 0;
    fragment.append(
      svgNode("rect", {
        x: x * 100,
        y: y * 100,
        width: 100,
        height: 100,
        fill: light ? "var(--light)" : "var(--dark)",
      }),
    );
    for (const [visible, text, dx, dy] of [
      [x === 0, label(boardSquare(i))[1], 7, 17],
      [y === 7, label(boardSquare(i))[0], 84, 91],
    ]) {
      if (!visible) continue;
      const coordinate = svgNode("text", {
        x: x * 100 + dx,
        y: y * 100 + dy,
        fill: light ? "#684732" : "#fff0d6",
        "font-size": 15,
        "font-weight": 700,
      });
      coordinate.textContent = text;
      fragment.append(coordinate);
    }
  }
  art.replaceChildren(fragment);
}
function drawArrow(best) {
  const overlay = $("overlay");
  const pivot = (move) => [
    50 + (visualIndex(move) % 8) * 100,
    50 + Math.floor(visualIndex(move) / 8) * 100,
  ];
  if (!best) {
    overlay.replaceChildren();
    return;
  }
  const [x, y] = pivot(best.from),
    [endX, endY] = pivot(best.to);
  const angle = Math.atan2(endY - y, endX - x),
    dx = Math.cos(angle),
    dy = Math.sin(angle);
  const tipX = endX - dx * 13,
    tipY = endY - dy * 13;
  const baseX = tipX - dx * 29,
    baseY = tipY - dy * 29;
  overlay.replaceChildren(
    svgNode("path", {
      d: `M${x},${y} L${baseX},${baseY}`,
      stroke: "#285b50",
      "stroke-width": 14,
      "stroke-linecap": "round",
      opacity: 0.8,
    }),
    svgNode("path", {
      d: `M${tipX},${tipY} L${baseX - dy * 18},${baseY + dx * 18} L${baseX + dy * 18},${baseY - dx * 18} Z`,
      fill: "#285b50",
      opacity: 0.86,
    }),
  );
}
function renderBoard() {
  const fresh = paintedFen !== state.fen;
  const reoriented = paintedFlip !== flipped;
  const animate =
    fresh &&
    paintedFen !== undefined &&
    !reoriented &&
    review === null &&
    state.last &&
    !reduceMotion.matches;
  if (reoriented) paintBoardArt();
  const targets = new Set(
    (intendedClaim ? state.claim_moves : state.legal)
      .filter((move) => move.from === selected)
      .map((move) => move.to),
  );
  for (const [index, button] of squares.entries()) {
    const square = boardSquare(index),
      piece = state.squares[square];
    button.dataset.square = label(square);
    button.dataset.index = square;
    button.tabIndex = index === focusIndex ? 0 : -1;
    button.setAttribute(
      "aria-label",
      label(square) +
        (piece
          ? " " +
            (own(piece, true) ? "White " : "Black ") +
            names[piece.toLowerCase()]
          : " empty"),
    );
    button.setAttribute("aria-pressed", square === selected ? "true" : "false");
    button.classList.toggle(
      "last",
      state.last?.from === square || state.last?.to === square,
    );
    button.classList.toggle("selected", selected === square);
    button.classList.toggle("check", state.check === square);
    button.classList.toggle("target", targets.has(square) && !piece);
    button.classList.toggle("capture", targets.has(square) && !!piece);
    button.classList.toggle(
      "premove",
      state.premove?.from === square || state.premove?.to === square,
    );
    button.classList.toggle(
      "drag-source",
      !!drag?.active && drag.from === square,
    );
    if (button.dataset.piece !== (piece || "")) {
      button.dataset.piece = piece || "";
      button.replaceChildren(...(piece ? [pieceSvg(piece)] : []));
      if (animate && piece && square === state.last.to) {
        const [from, to] = [visualIndex(state.last.from), index];
        button.firstElementChild.animate(
          [
            {
              transform: `translate(${((from % 8) - (to % 8)) * 110}%, ${(Math.floor(from / 8) - Math.floor(to / 8)) * 110}%)`,
            },
            { transform: "translate(0,0)" },
          ],
          { duration: 185, easing: "cubic-bezier(.2,.8,.2,1)" },
        );
      }
    }
  }
  paintedFen = state.fen;
  paintedFlip = flipped;
}
function player(node, white) {
  const engine = state.human_white !== null && state.human_white !== white;
  if (node.dataset.signature !== `${white}/${engine}`) {
    node.dataset.signature = `${white}/${engine}`;
    const mark = document.createElement("span");
    mark.className = white ? "player-mark ivory" : "player-mark ebony";
    mark.append(pieceSvg(white ? "K" : "k"));
    const name = document.createElement("span");
    name.className = "player-name";
    const role = document.createElement("small");
    role.textContent = engine
      ? `Engine · ${state.settings.elo}`
      : state.human_white === null
        ? "Local player"
        : "Human";
    name.append(white ? "White" : "Black", role);
    const time = document.createElement("span");
    time.className = "clock";
    const regular = document.createElement("span");
    const low = document.createElement("span");
    low.className = "clock-low";
    time.append(regular, low);
    node.replaceChildren(mark, name, time);
  }
  const time = node.lastElementChild;
  time.classList.toggle(
    "active",
    state.white === white && !state.status && review === null,
  );
}
function updateClocks() {
  for (const [id, slot] of [
    ["top-player", flipped ? 0 : 1],
    ["bottom-player", flipped ? 1 : 0],
  ]) {
    const time = $(id).lastElementChild;
    const ms = state.clocks[slot];
    const text = state.timed ? clock(ms) : "∞";
    if (time.textContent === text) continue;
    const [regular, low] = time.children;
    const urgent = state.timed && ms <= 10000;
    const active = urgent ? low : regular;
    const inactive = urgent ? regular : low;
    if (inactive.textContent) inactive.textContent = "";
    active.textContent = text;
  }
}
function renderHistory() {
  const signature = JSON.stringify([state.history, state.ply]);
  if (signature === renderedHistory) return;
  renderedHistory = signature;
  const target = $("history");
  const fragment = document.createDocumentFragment();
  let row;
  for (const [index, ply] of state.history.entries()) {
    if (ply.white || !row) {
      row = document.createElement("div");
      row.className = "move-row";
      const number = document.createElement("span");
      number.className = "move-number";
      number.textContent = ply.number + ".";
      row.append(number);
      if (!ply.white) row.append(document.createElement("span"));
      fragment.append(row);
    }
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = ply.san;
    button.setAttribute(
      "aria-current",
      index + 1 === state.ply ? "true" : "false",
    );
    button.setAttribute(
      "aria-label",
      `${ply.number} ${ply.white ? "White" : "Black"} ${ply.san}`,
    );
    button.addEventListener("click", () => goReview(index + 1));
    row.append(button);
  }
  if (!row) {
    const empty = document.createElement("p");
    empty.className = "move-empty";
    empty.textContent = "Make the first move.";
    fragment.append(empty);
  }
  target.replaceChildren(fragment);
  const active = target.querySelector("[aria-current=true]");
  if (active)
    target.scrollTop = Math.max(
      0,
      active.offsetTop - target.clientHeight + active.offsetHeight + 4,
    );
  $("move-count").textContent =
    state.history.length + (state.history.length === 1 ? " ply" : " plies");
}
function render() {
  if (!state || !config) return;
  const board = JSON.stringify([
    state.revision,
    state.ply,
    selected,
    intendedClaim,
    flipped,
    state.analysis,
    state.premove,
  ]);
  const view = JSON.stringify([board, review, state.thinking, state.error]);
  if (view === renderedView) {
    updateClocks();
    return;
  }
  renderedView = view;
  const analysis = state.analysis;
  const matching = analysis?.ply === state.ply;
  if (board !== renderedBoard) {
    renderBoard();
    renderHistory();
    drawArrow(matching ? analysis.best : null);
    renderedBoard = board;
  }
  player($("top-player"), flipped);
  player($("bottom-player"), !flipped);
  updateClocks();
  $("subtitle").textContent =
    (state.human_white === null ? "Local game" : "Play the engine") +
    " · " +
    (state.chess960 ? "Chess960 · " : "") +
    (state.timed ? state.settings.minutes + "+" + state.settings.increment : "Untimed");
  const status =
    review !== null
      ? `Review · ${state.ply}/${state.history.length}`
      : state.status
        ? `${state.status.result} · ${state.status.reason}`
        : intendedClaim
          ? "Select the move for your draw claim"
          : !humanTurn() && state.thinking
            ? "Engine is thinking"
            : (state.white ? "White" : "Black") +
              " to move" +
              (state.check !== null ? " · Check" : "");
  if ($("status").textContent !== status) $("status").textContent = status;
  const latest =
    matching || (review === null && analysis?.ply + 1 === state.ply);
  const cp = latest ? analysis.score : 0;
  $("score").textContent = latest
    ? analysis.mate === null
      ? (cp >= 0 ? "+" : "") + (cp / 100).toFixed(2)
      : `M${analysis.mate}`
    : "–";
  $("telemetry").hidden = !latest;
  if (latest)
    $("telemetry").textContent =
      `${analysis.source} · Depth ${analysis.depth} · ${analysis.elapsed_ms} ms`;
  const whiteShare = 50 + 47 * Math.tanh(cp / 450);
  $("eval-fill").style.height = (flipped ? 100 - whiteShare : whiteShare) + "%";
  $("eval-fill").style.inset = flipped ? "0 0 auto" : "auto 0 0";
  $("eval-fill").parentElement.setAttribute(
    "aria-valuenow",
    Math.max(-8, Math.min(8, cp / 100)),
  );
  $("analyze").disabled =
    state.thinking || (!humanTurn() && !state.status && review === null);
  $("analyze").textContent = state.thinking ? "Searching…" : "Analyze";
  $("first").disabled = $("previous").disabled = state.ply === 0;
  $("next").disabled = $("live").disabled = review === null;
  $("undo").disabled = !state.history.length;
  $("claim").hidden =
    review !== null || (!state.claim && !state.claim_moves.length);
  $("claim").setAttribute("aria-pressed", String(intendedClaim));
  $("clear-premove").hidden = !state.premove;
  if (state.error) showError(state.error);
}
function goReview(ply) {
  if (!state || busy) return;
  review = ply >= state.history.length ? null : Math.max(0, ply);
  epoch++;
  selected = null;
  intendedClaim = false;
  loadState().catch((error) => showError(error.message));
}
function chooseMove(moves, white, premove) {
  if (moves.length === 1) {
    change(premove ? "premove" : intendedClaim ? "claim" : "move", {
      movement: moves[0],
    });
    return;
  }
  const choices = $("promotion-choices");
  choices.replaceChildren();
  for (const move of moves) {
    const button = document.createElement("button");
    button.type = "button";
    button.setAttribute("aria-label", "Promote to " + names[move.promotion]);
    button.append(
      pieceSvg(white ? move.promotion.toUpperCase() : move.promotion),
    );
    button.onclick = () => {
      $("promotion").close();
      chooseMove([move], white, premove);
    };
    choices.append(button);
  }
  $("promotion").showModal();
}
function interact(to, from = selected) {
  if (!state || busy || review !== null || state.status) return;
  showError("");
  const premove = canPremove();
  if (!humanTurn() && !premove) return;
  const side = premove ? state.human_white : state.white;
  if (from !== null && from !== to) {
    let moves = (intendedClaim ? state.claim_moves : state.legal).filter(
      (move) => move.from === from && move.to === to,
    );
    if (premove && !own(state.squares[to], side)) {
      const pawn = state.squares[from]?.toLowerCase() === "p";
      moves =
        pawn && (to < 8 || to >= 56)
          ? [...state.settings.rules.promotions].map((promotion) => ({ from, to, promotion }))
          : [{ from, to, promotion: null }];
    }
    if (moves.length) {
      chooseMove(moves, side, premove);
      return;
    }
  }
  selected = selected !== to && own(state.squares[to], side) ? to : null;
  render();
}

function setFocusIndex(index) {
  if (index === focusIndex) return;
  squares[focusIndex].tabIndex = -1;
  focusIndex = index;
  squares[focusIndex].tabIndex = 0;
}

function navigateBoard(action) {
  const delta = { up: -8, down: 8, left: -1, right: 1 }[action];
  if (!delta) return false;
  if (
    (delta === -1 && focusIndex % 8 === 0) ||
    (delta === 1 && focusIndex % 8 === 7)
  )
    return true;
  setFocusIndex(Math.max(0, Math.min(63, focusIndex + delta)));
  squares[focusIndex].focus();
  return true;
}
$("board").addEventListener("keydown", event => {
  const action = controlAction(event);
  if (action && navigateBoard(action)) event.preventDefault();
});
$("board").addEventListener("click", (event) => {
  const square = event.target.closest(".square");
  if (square && !ignoreClick) {
    setFocusIndex(squares.indexOf(square));
    interact(Number(square.dataset.index));
  }
});
$("board").addEventListener("pointerdown", (event) => {
  if (
    !state ||
    review !== null ||
    state.status ||
    event.button !== 0 ||
    !event.isPrimary
  )
    return;
  const square = event.target.closest(".square");
  if (!square) return;
  const from = Number(square.dataset.index);
  if (
    (!humanTurn() && !canPremove()) ||
    !own(state.squares[from], humanTurn() ? state.white : state.human_white)
  )
    return;
  drag = {
    from,
    x: event.clientX,
    y: event.clientY,
    id: event.pointerId,
    active: false,
    size: square.clientWidth,
  };
});
window.addEventListener("pointermove", (event) => {
  if (!drag || drag.id !== event.pointerId) return;
  if (
    !drag.active &&
    Math.hypot(event.clientX - drag.x, event.clientY - drag.y) >= 6
  ) {
    const piece = state.squares[drag.from];
    if (!piece) {
      drag = null;
      return;
    }
    drag.active = true;
    squares[visualIndex(drag.from)].classList.add("drag-source");
    selected = drag.from;
    drag.ghost = pieceSvg(piece);
    drag.ghost.classList.add("drag-piece");
    drag.ghost.style.width = drag.size + "px";
    drag.ghost.style.height = drag.size + "px";
    document.body.append(drag.ghost);
    render();
  }
  if (drag.active) {
    drag.ghost.style.left = event.clientX + "px";
    drag.ghost.style.top = event.clientY + "px";
  }
});
function endDrag(event) {
  if (!drag || drag.id !== event.pointerId) return;
  const { active, from, ghost } = drag;
  drag = null;
  if (!active) return;
  ghost.remove();
  squares[visualIndex(from)].classList.remove("drag-source");
  ignoreClick = true;
  setTimeout(() => {
    ignoreClick = false;
  }, 0);
  const target =
    event.type === "pointerup" &&
    document.elementFromPoint(event.clientX, event.clientY)?.closest(".square");
  if (target && Number(target.dataset.index) !== from)
    interact(Number(target.dataset.index), from);
}
window.addEventListener("pointerup", endDrag);
window.addEventListener("pointercancel", endDrag);

async function fillNotation() {
  const ticket = ++sheetQuote;
  const text =
    $("format").value === "FEN"
      ? state.fen
      : await (await request("/api/pgn")).text();
  if (ticket === sheetQuote) $("notation-text").value = text;
}
$("notation").onclick = () => {
  if (!state) return;
  void showPiDialog($("exchange"), "shape:knight");
  showError("");
  fillNotation().catch((error) => showError(error.message));
};
$("format").onchange = () =>
  fillNotation().catch((error) => showError(error.message));
$("import").onclick = async () => {
  const action = $("format").value === "FEN" ? "import_fen" : "import_pgn";
  if (await change(action, { text: $("notation-text").value }))
    $("exchange").close();
};
$("copy").onclick = async () => {
  try {
    await navigator.clipboard.writeText($("notation-text").value);
    $("copy").textContent = "Copied";
    setTimeout(() => {
      $("copy").textContent = "Copy";
    }, 1200);
  } catch (error) {
    $("notation-text").select();
    showError(error.message);
  }
};
$("download").onclick = () => {
  const anchor = document.createElement("a");
  const url = URL.createObjectURL(
    new Blob([$("notation-text").value], { type: "text/plain" }),
  );
  anchor.href = url;
  anchor.download = "chess." + $("format").value.toLowerCase();
  anchor.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
};
$("flip").onclick = () => {
  flipped = !flipped;
  render();
};
$("new").onclick = () => change("restart");
$("undo").onclick = () => change("undo");
$("analyze").onclick = () => change("analyze", { ply: review }, true);
$("claim").onclick = () => {
  if (state.claim) change("claim", { movement: null });
  else {
    intendedClaim = !intendedClaim;
    selected = null;
    render();
  }
};
$("clear-premove").onclick = () => change("premove", { movement: null });
$("first").onclick = () => goReview(0);
$("previous").onclick = () => goReview(state.ply - 1);
$("next").onclick = () => goReview(state.ply + 1);
$("live").onclick = () => goReview(state.history.length);

function dispatchControl(action) {
  if (!state || document.querySelector("dialog[open]")) return;
  if (navigateBoard(action)) return;
  if (action === "activate") {
    interact(focusIndex);
  } else if (action === "cancel") {
    selected = null;
    intendedClaim = false;
    if (state.premove) change("premove", { movement: null });
    render();
  } else {
    $(action)?.click();
  }
}
const controlAction = configureControls({
  launcher: $("input-settings"), touch: $("touch-controls"), dispatch: dispatchControl,
  defaults: {
    up: ["ArrowUp"], down: ["ArrowDown"], left: ["ArrowLeft"], right: ["ArrowRight"],
    activate: [], cancel: ["Escape"], flip: ["f"], undo: ["u"], analyze: ["a"],
    previous: ["["], next: ["]"], first: ["Home"], live: ["End"],
  },
});
document.addEventListener("keydown", (event) => {
  if (event.defaultPrevented || !state || document.querySelector("dialog[open]")) return;
  const action = controlAction(event);
  if (!action || ["up", "down", "left", "right"].includes(action)) return;
  event.preventDefault();
  dispatchControl(action);
});
const shell = themeControl($("theme"));
let setup, palette;
function showSetup() {
  const fields = $("setup-fields");
  fields.replaceChildren();
  select(fields, "Opponent", [["computer", "Computer"], ["human", "Local two-player"]],
    setup.opponent, value => { setup.opponent = value; });
  select(fields, "Play as", [["white", "White"], ["black", "Black"], ["random", "Random"]],
    setup.side, value => { setup.side = value; });
  slider(fields, "Engine strength (Elo)", setup.elo, 600, 2600, 1, value => { setup.elo = value; });
  toggle(fields, "God Mode", setup.god_mode, value => { setup.god_mode = value; });
  select(fields, "Variant", [["standard", "Standard"], ["chess960", "Chess960"]],
    setup.variant.kind, kind => {
      setup.variant = kind === "standard" ? {kind} : {kind, index: 518};
      variantIndex.hidden = kind === "standard";
    });
  const variantIndex = document.createElement("div");
  fields.append(variantIndex);
  variantIndex.hidden = setup.variant.kind === "standard";
  slider(variantIndex, "Chess960 position", setup.variant.index ?? 518, 0, 959, 1,
    index => { setup.variant.index = index; });
  select(fields, "Theme", [["system", "System"], ["dark", "Obsidienne"], ["light", "Brume"]],
    palette, value => { palette = value; });
  const clocks = section(fields, "Clock");
  toggle(clocks, "Timed game", setup.timed, value => { setup.timed = value; });
  slider(clocks, "Minutes per side", setup.minutes, 1, 180, 1, value => { setup.minutes = value; });
  slider(clocks, "Increment (seconds)", setup.increment, 0, 60, 1, value => { setup.increment = value; });
  const rules = section(fields, "Rules");
  toggle(rules, "Premoves", setup.premoves, value => { setup.premoves = value; });
  for (const [key, label] of [["castling", "Castling"], ["en_passant", "En passant"],
    ["fifty_move", "Move-count draws"], ["repetition", "Repetition draws"],
    ["insufficient_material", "Insufficient material"], ["auto_claim", "Claim draws automatically"]]) {
    toggle(rules, label, setup.rules[key], value => { setup.rules[key] = value; });
  }
  const promotions = section(rules, "Promotion pieces");
  for (const [piece, label] of [["q", "Queen"], ["r", "Rook"], ["b", "Bishop"], ["n", "Knight"]]) {
    toggle(promotions, label, setup.rules.promotions.includes(piece), value => {
      setup.rules.promotions = value ? setup.rules.promotions + piece : setup.rules.promotions.replace(piece, "");
    });
  }
}
$("game-settings").onclick = () => {
  if (!state) return;
  setup = structuredClone(state.settings);
  palette = shell.get();
  showSetup();
  void showPiDialog($("setup"), "shape:king");
  showError("");
};
$("setup-form").onsubmit = async event => {
  event.preventDefault();
  const changed = JSON.stringify(setup) !== JSON.stringify(state.settings);
  if (!changed || await change("configure", {settings: setup})) {
    shell.set(palette);
    $("setup").close();
  }
};
transfer($("setup-transfer"), candidate => {
  if (!$("setup").open) return;
  const {settings, theme} = candidate;
  if (!settings?.rules || typeof settings.rules.promotions !== "string"
      || !["standard", "chess960"].includes(settings.variant?.kind)
      || !["system", "dark", "light"].includes(theme)) throw Error("Invalid chess settings.");
  setup = settings;
  palette = theme;
  showSetup();
  showError("");
}, () => ({settings: setup, theme: palette}), "chess-settings.json", showError);

async function poll() {
  try {
    if (!config) {
      config = await (await request("/api/config")).json();
      for (const [role, value] of Object.entries(config.theme)) {
        if (role === "accent" && value.toLowerCase() === "#d4a15e") continue;
        document.documentElement.style.setProperty("--" + role, value);
      }
    }
    if (!busy) await loadState();
  } catch (error) {
    showError(error.message);
  } finally {
    setTimeout(poll, 230);
  }
}
poll();
