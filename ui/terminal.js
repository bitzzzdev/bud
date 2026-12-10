const terminalDialog = el("terminal-dialog");
const terminalTabs = new Map();
const terminalEncoder = new TextEncoder();
let terminalSelection = null;
let terminalSequence = 0;
let terminalAssets;

function terminalScript(path) {
  return new Promise((resolve, reject) => {
    const script = document.createElement("script");
    script.src = path;
    script.onload = resolve;
    script.onerror = () => { script.remove(); reject(new Error("Could not load the terminal.")); };
    document.head.append(script);
  });
}

function loadTerminal() {
  if (!terminalAssets) {
    const css = document.createElement("link");
    css.rel = "stylesheet";
    css.href = "/vendor/xterm.css";
    document.head.append(css);
    terminalAssets = (window.Terminal ? Promise.resolve() : terminalScript("/vendor/xterm.js"))
      .then(() => terminalScript("/vendor/xterm-fit.js"))
      .catch(error => { css.remove(); terminalAssets = undefined; throw error; });
  }
  return terminalAssets;
}

function terminalStatus(text) {
  el("terminal-status").textContent = text;
}

function selectTerminal(id) {
  terminalSelection = id;
  for (const [key, tab] of terminalTabs) {
    tab.panel.hidden = key !== id;
    tab.button.setAttribute("aria-selected", String(key === id));
  }
  const tab = terminalTabs.get(id);
  if (tab && terminalDialog.open) {
    tab.fit.fit();
    tab.terminal.focus();
    terminalStatus(tab.status);
  }
}

function removeTerminal(id) {
  const tab = terminalTabs.get(id);
  if (!tab) return;
  terminalTabs.delete(id);
  tab.socket.close();
  tab.resize.disconnect();
  tab.terminal.dispose();
  tab.navigation.remove();
  tab.panel.remove();
  if (id === terminalSelection) selectTerminal([...terminalTabs.keys()].at(-1) ?? null);
  if (!terminalTabs.size) terminalStatus("Open a tab to start a shell on the VPS.");
  el("terminal-new").disabled = !setup?.terminal || terminalTabs.size >= 8;
}

function openTerminalTab() {
  if (!setup?.terminal || terminalTabs.size >= 8) return;
  const id = ++terminalSequence;
  const label = "Terminal " + id;
  const navigation = document.createElement("div");
  navigation.className = "terminal-tab";
  const button = document.createElement("button");
  button.className = "secondary";
  button.type = "button";
  button.textContent = label;
  button.id = "terminal-tab-" + id;
  button.setAttribute("role", "tab");
  button.setAttribute("aria-controls", "terminal-panel-" + id);
  button.addEventListener("click", () => selectTerminal(id));
  const close = document.createElement("button");
  close.type = "button";
  close.className = "secondary";
  close.textContent = "×";
  close.setAttribute("aria-label", "Close " + label);
  close.addEventListener("click", () => removeTerminal(id));
  navigation.append(button, close);
  el("terminal-tabs").append(navigation);

  const panel = document.createElement("div");
  panel.className = "terminal-panel";
  panel.id = "terminal-panel-" + id;
  panel.setAttribute("role", "tabpanel");
  panel.setAttribute("aria-labelledby", button.id);
  el("terminal-panels").append(panel);
  const terminal = new Terminal({
    cursorBlink: true, scrollback: 2500, fontSize: 14, fontFamily: "ui-monospace, monospace",
    theme: {background:"#0c0c0c", foreground:"#f2f2f2"}
  });
  const fit = new FitAddon.FitAddon();
  terminal.loadAddon(fit);
  terminal.open(panel);
  const scheme = location.protocol === "https:" ? "wss:" : "ws:";
  const socket = new WebSocket(scheme + "//" + location.host + "/api/terminal");
  socket.binaryType = "arraybuffer";
  const resize = new ResizeObserver(() => {
    if (terminalDialog.open && id === terminalSelection) fit.fit();
  });
  resize.observe(panel);
  const tab = {terminal, fit, navigation, button, panel, socket, resize, status:"Connecting to the VPS shell…"};
  terminalTabs.set(id, tab);
  selectTerminal(id);
  el("terminal-new").disabled = terminalTabs.size >= 8;

  const update = text => {
    tab.status = text;
    if (id === terminalSelection) terminalStatus(text);
  };
  const sendSize = ({rows, cols}) => {
    if (socket.readyState === WebSocket.OPEN) socket.send(JSON.stringify({rows, cols}));
  };
  socket.onopen = () => {
    update("Connected to the VPS.");
    sendSize(terminal);
  };
  socket.onmessage = message => {
    if (message.data instanceof ArrayBuffer) terminal.write(new Uint8Array(message.data));
    else terminal.writeln("\r\n" + message.data);
  };
  socket.onerror = () => update("Terminal connection failed. Check your session and the VPS setting.");
  socket.onclose = () => {
    if (terminalTabs.has(id) && tab.status !== "Terminal connection failed. Check your session and the VPS setting.") {
      update("Terminal closed. Open a new tab to reconnect.");
    }
  };
  terminal.onResize(sendSize);
  terminal.onData(text => {
    if (socket.readyState !== WebSocket.OPEN) return;
    const bytes = terminalEncoder.encode(text);
    for (let offset = 0; offset < bytes.length; offset += 8192) {
      socket.send(bytes.subarray(offset, offset + 8192));
    }
  });
}

el("show-terminal").addEventListener("click", () => {
  terminalDialog.showModal();
  el("terminal-new").disabled = !setup?.terminal || terminalTabs.size >= 8;
  if (!setup?.terminal) {
    terminalStatus('Enable terminal_shell = "/bin/bash" in the VPS desk.toml, then restart BUD.');
  } else if (terminalTabs.size) {
    selectTerminal(terminalSelection);
  } else {
    terminalStatus("Open a tab to start a shell on the VPS.");
  }
});
el("terminal-new").addEventListener("click", async () => {
  el("terminal-new").disabled = true;
  terminalStatus("Loading terminal…");
  try {
    await loadTerminal();
    if (terminalDialog.open && setup?.terminal && !el("desk").hidden) openTerminalTab();
  } catch (error) {
    terminalStatus(error.message);
  } finally {
    el("terminal-new").disabled = !setup?.terminal || terminalTabs.size >= 8;
  }
});
document.addEventListener("bud-signed-out", () => {
  for (const id of terminalTabs.keys()) removeTerminal(id);
  terminalDialog.close();
});
