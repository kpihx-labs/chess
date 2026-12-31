export const directions = ['up', 'down', 'left', 'right'];
export const title = value => value.replaceAll('_', ' ').replace(/^./, c => c.toUpperCase());
const keyLabels = { ArrowUp: '↑', ArrowDown: '↓', ArrowLeft: '←', ArrowRight: '→', ' ': 'Space' };

export function capture(button, update, prompt = 'Press a key') {
  button.type = 'button';
  button.onclick = () => {
    const previous = button.textContent;
    button.textContent = prompt;
    button.dataset.capturing = '';
    function stop() {
      delete button.dataset.capturing;
      button.textContent = previous;
      button.removeEventListener('keydown', key);
      button.removeEventListener('blur', stop);
    }
    function key(event) {
      if (event.repeat || event.isComposing || ['Shift', 'Control', 'Alt', 'Meta'].includes(event.key)) return;
      if (event.key === 'Tab') return;
      event.preventDefault();
      event.stopPropagation();
      stop();
      if (event.key !== 'Escape') update(event);
    }
    button.addEventListener('keydown', key);
    button.addEventListener('blur', stop, { once: true });
  };
}

export function field(parent, caption, input) {
  const label = document.createElement('label');
  label.className = 'setting-field';
  const name = document.createElement('span');
  name.textContent = caption;
  label.append(name, input);
  parent.append(label);
  return input;
}

export function select(parent, caption, choices, value, change) {
  const input = document.createElement('select');
  for (const [id, label] of choices) input.add(new Option(label, id));
  input.value = value;
  input.onchange = () => change(input.value);
  return field(parent, caption, input);
}

export function toggle(parent, caption, checked, change) {
  const input = document.createElement('input');
  input.type = 'checkbox';
  input.setAttribute('role', 'switch');
  input.checked = checked;
  input.onchange = () => change(input.checked);
  return field(parent, caption, input);
}

export function slider(parent, caption, value, min, max, step, change) {
  const input = document.createElement('input');
  input.type = 'range';
  Object.assign(input, { min, max, step, value });
  const output = document.createElement('output');
  output.value = value;
  input.oninput = () => {
    output.value = input.value;
    change(input.valueAsNumber);
  };
  field(parent, caption, input).after(output);
  return input;
}

export function section(parent, caption, open = false) {
  const details = document.createElement('details');
  const summary = document.createElement('summary');
  const content = document.createElement('div');
  summary.textContent = caption;
  details.open = open;
  content.className = 'setting-fields';
  details.append(summary, content);
  parent.append(details);
  return content;
}

export function keyboard(parent, bindings, report) {
  for (const [action, keys] of Object.entries(bindings)) {
    const row = document.createElement('div');
    row.className = 'binding-line';
    const name = document.createElement('span');
    name.textContent = title(action);
    const clear = document.createElement('button');
    clear.type = 'button';
    clear.textContent = '×';
    clear.setAttribute('aria-label', `Clear ${title(action)} keys`);
    const button = document.createElement('button');
    button.setAttribute('aria-label', `Remap ${title(action)}`);
    function render() {
      button.textContent = keys.map(key => keyLabels[key] ?? key.replace(/^code:/, '')).join(' / ') || 'Assign key';
      clear.disabled = !keys.length;
    }
    capture(button, event => {
      const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
      const code = `code:${event.code}`;
      const conflict = Object.entries(bindings).find(([other, inputs]) =>
        other !== action && (inputs.includes(key) || inputs.includes(code)));
      if (conflict) {
        report(`Already assigned to ${title(conflict[0])}.`);
        return;
      }
      keys.splice(0, keys.length, key);
      report('');
      render();
    });
    clear.onclick = () => { keys.length = 0; report(''); render(); };
    render();
    row.append(name, button, clear);
    parent.append(row);
  }
}

export function gamepad(parent, profile) {
  slider(parent, 'Stick deadzone', profile.deadzone, .05, .95, .01, value => { profile.deadzone = value; });
  const choices = [
    ['', 'Unassigned'],
    ...Array.from({ length: 32 }, (_, i) => [`button:${i}`, `Button ${i + 1}`]),
    ...Array.from({ length: 16 }, (_, i) => ['-', '+'].map(sign => [`axis:${i}:${sign}`, `Axis ${i + 1} ${sign}`])).flat(),
  ];
  for (const [action, controls] of Object.entries(profile.bindings)) {
    for (const [kind, caption] of [['button', 'button'], ['axis', 'axis']]) {
      let current = controls.find(value => value.startsWith(`${kind}:`)) ?? '';
      const options = choices.filter(([value]) => !value || value.startsWith(`${kind}:`));
      if (!options.some(([value]) => value === current)) options.push([current, current]);
      select(parent, `${title(action)} · ${caption}`, options, current, value => {
        if (current) controls.splice(controls.indexOf(current), 1);
        if (value) controls.push(value);
        current = value;
      });
    }
  }
}

export function transfer(file, load, save, name, report) {
  const input = document.createElement('input');
  input.type = 'file';
  input.accept = '.json,application/json';
  input.hidden = true;
  const row = document.createElement('div');
  row.className = 'settings-transfer';
  for (const [label, click] of [
    ['Import JSON', () => input.click()],
    ['Export JSON', () => {
      try {
        const url = URL.createObjectURL(new Blob([JSON.stringify(save(), null, 2)], { type: 'application/json' }));
        const link = document.createElement('a');
        link.href = url;
        link.download = name;
        link.click();
        setTimeout(() => URL.revokeObjectURL(url), 1000);
      } catch (error) { report(error.message); }
    }],
  ]) {
    const button = document.createElement('button');
    button.type = 'button';
    button.textContent = label;
    button.onclick = click;
    row.append(button);
  }
  input.onchange = async () => {
    const [selected] = input.files;
    input.value = '';
    if (!selected) return;
    try { load(JSON.parse(await selected.text())); }
    catch (error) { report(error.message); }
  };
  file.append(row, input);
}
