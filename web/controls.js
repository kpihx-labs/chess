// Local keyboard, controller and touch bindings for browser commands.
const directions = ['up', 'down', 'left', 'right'];
const controls = /^(button:\d{1,2}|axis:\d{1,2}:[+-])$/;

export function configureControls({ defaults, dispatch, launcher, touch }) {
  const actions = Object.keys(defaults);
  const storageKey = 'game-controls.v1';
  const fallback = {
    keyboard: defaults,
    gamepad: { deadzone: 0.55, bindings: Object.fromEntries(actions.map(action => [action, []])) },
    touch: { pad: Object.fromEntries(directions.map(direction => [direction, direction])) },
  };
  Object.assign(fallback.gamepad.bindings, {
    up: ['button:12', 'axis:1:-'], down: ['button:13', 'axis:1:+'],
    left: ['button:14', 'axis:0:-'], right: ['button:15', 'axis:0:+'],
  });

  for (const [action, button] of [["activate", "button:0"], ["cancel", "button:1"], ["hint", "button:0"]]) {
    if (Object.hasOwn(defaults, action)) fallback.gamepad.bindings[action] = [button];
  }

  function validate(candidate) {
    for (const [mapping, pattern] of [
      [candidate.keyboard, /^.{1,48}$/s], [candidate.gamepad.bindings, controls],
    ]) {
      const inputs = new Set();
      if (Object.keys(mapping).length !== actions.length) throw Error('Expected bindings for every action.');
      for (const action of actions) {
        const entries = mapping[action];
        if (!Array.isArray(entries)) throw Error(`Expected an input list for ${action}.`);
        for (const value of entries) {
          if (typeof value !== 'string' || !pattern.test(value) || inputs.has(value)) {
            throw Error(`Invalid or duplicated input for ${action}.`);
          }
          inputs.add(value);
        }
      }
    }
    const { deadzone } = candidate.gamepad;
    if (!Number.isFinite(deadzone) || deadzone <= 0 || deadzone >= 1) throw Error('Use a deadzone between 0 and 1.');
    if (directions.some(direction => candidate.touch.pad[direction] !== null &&
        !actions.includes(candidate.touch.pad[direction]))) throw Error('Use a known action or null per touch button.');
    return candidate;
  }

  let profile = fallback;
  try {
    const saved = localStorage.getItem(storageKey);
    if (saved) profile = validate(JSON.parse(saved));
  } catch {}

  const dialog = document.createElement('dialog');
  dialog.className = 'controls-dialog';
  dialog.innerHTML = `<form method="dialog">
    <h2>Controls</h2>
    <label>Bindings JSON <textarea rows="12" spellcheck="false"></textarea></label>
    <p role="status"></p>
    <button value="close">Close</button>
    <button type="button" class="reset">Defaults</button>
    <button type="button" class="apply">Apply</button>
  </form>`;
  document.body.append(dialog);
  const editor = dialog.querySelector('textarea');
  const status = dialog.querySelector('[role=status]');
  launcher.onclick = () => {
    editor.value = JSON.stringify(profile, null, 2);
    status.textContent = '';
    dialog.showModal();
  };
  dialog.querySelector('.reset').onclick = () => {
    editor.value = JSON.stringify(fallback, null, 2);
  };
  dialog.querySelector('.apply').onclick = () => {
    try {
      const next = validate(JSON.parse(editor.value));
      localStorage.setItem(storageKey, JSON.stringify(next));
      profile = next;
      renderTouch();
      dialog.close();
    } catch (error) {
      status.textContent = error.message;
    }
  };

  function renderTouch() {
    for (const button of touch.querySelectorAll('button')) {
      const action = profile.touch.pad[button.dataset.direction];
      button.disabled = action === null;
      button.setAttribute('aria-label', action ?? 'Unassigned');
      button.title = action ?? 'Unassigned';
    }
  }
  renderTouch();
  touch.addEventListener('click', event => {
    const button = event.target.closest('button');
    if (button && !dialog.open) dispatch(profile.touch.pad[button.dataset.direction]);
  });

  let pressed = new Set();
  function poll() {
    const next = new Set();
    if (document.hasFocus()) {
      for (const pad of navigator.getGamepads()) {
        if (!pad?.connected) continue;
        for (const [action, keys] of Object.entries(profile.gamepad.bindings)) {
          for (const key of keys) {
            const [device, index, sign] = key.split(':');
            const active = device === 'button' ? pad.buttons[index]?.pressed :
              (pad.axes[index] ?? 0) * (sign === '-' ? -1 : 1) >= profile.gamepad.deadzone;
            if (!active) continue;
            const id = `${pad.index}:${key}`;
            next.add(id);
            if (!pressed.has(id) && !document.querySelector('dialog[open]')) dispatch(action);
          }
        }
      }
    }
    pressed = next;
    requestAnimationFrame(poll);
  }
  if (navigator.getGamepads) requestAnimationFrame(poll);

  return event => {
    if (dialog.open || event.isComposing || event.altKey || event.ctrlKey || event.metaKey ||
        event.target.closest?.('input, textarea, select, [contenteditable=true]')) return null;
    const bindings = Object.entries(profile.keyboard);
    const physical = bindings.find(([, keys]) => keys.includes(`code:${event.code}`));
    const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
    return (physical ?? bindings.find(([, keys]) => keys.includes(key)))?.[0] ?? null;
  };
}
