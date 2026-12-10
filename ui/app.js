const byId = (id) => document.getElementById(id);
const preset = byId("preset");
const base = byId("base");
const key = byId("key");
const host = byId("host");
const model = byId("model");
const thread = byId("thread");
const prompt = byId("prompt");
const status = byId("status");
const approval = byId("approval");

let providers = [];
let hosts = [];
let catalog = [];
let history = [];
let proposal = null;
let busy = false;

async function call(path, data) {
  const options = data === undefined ? {} : {
    method: "POST",
    headers: {"Content-Type": "application/json", "X-VPS-Desk": "1"},
    body: JSON.stringify(data)
  };
  const response = await fetch("/api/" + path, options);
  const body = await response.json();
  if (!response.ok) throw new Error(body.error || "Request failed.");
  return body;
}

function provider() {
  return {base: base.value.trim(), key: key.value};
}

function controls() {
  const selected = hosts.find((item) => item.id === host.value);
  byId("profile").textContent = selected
    ? selected.services.length + " configured services"
    : hosts.length ? "Chat mode" : "Add an SSH profile in agent.toml to enable VPS operations.";
  byId("context").textContent = [model.value || "Choose a model", selected?.id || "Chat mode"].join(" · ");
  byId("send").disabled = busy || !!proposal || !model.value;
  byId("clear").disabled = busy;
  byId("fetch").disabled = busy;
  for (const control of [preset, base, key, host, model, byId("free"), byId("tools"), byId("search")]) {
    control.disabled = busy || !!proposal;
  }
}

function listModels() {
  const search = byId("search").value.trim().toLowerCase();
  const previous = model.value;
  const visible = catalog.filter((item) =>
    (!byId("free").checked || item.free) &&
    (!byId("tools").checked || item.tools === true) &&
    (item.name + " " + item.id).toLowerCase().includes(search)
  );
  model.replaceChildren(new Option(visible.length ? "Select a model" : "No matching models", ""));
  for (const item of visible) {
    const suffix = [item.free ? "Free" : "", item.tools ? "Tools" : ""].filter(Boolean).join(" · ");
    model.add(new Option(item.id + (suffix ? " — " + suffix : ""), item.id));
  }
  if (visible.some((item) => item.id === previous)) model.value = previous;
  byId("catalog").textContent = catalog.length ? visible.length + " of " + catalog.length + " models" : "Load the live provider catalog.";
  controls();
}

function resetProvider() {
  key.value = "";
  history = [];
  thread.replaceChildren(empty.cloneNode(true));
  prompt.value = "";
  status.textContent = "";
  catalog = [];
  listModels();
}

preset.addEventListener("change", () => {
  base.value = providers.find(([name]) => name === preset.value)?.[1] || "";
  byId("free").checked = preset.value === "Kilo Gateway";
  resetProvider();
});
base.addEventListener("change", () => {
  if (base.value !== providers.find(([name]) => name === preset.value)?.[1]) preset.value = "Custom";
  resetProvider();
});
for (const id of ["search", "free", "tools"]) byId(id).addEventListener("input", listModels);
for (const input of [host, model]) input.addEventListener("change", controls);

byId("fetch").addEventListener("click", async () => {
  busy = true;
  controls();
  byId("catalog").textContent = "Fetching models…";
  try {
    catalog = (await call("models", provider())).models;
    listModels();
    if (!catalog.length) byId("catalog").textContent = "The provider returned an empty catalog.";
  } catch (error) {
    catalog = [];
    listModels();
    byId("catalog").textContent = error.message;
  } finally {
    busy = false;
    controls();
  }
});

function entry(label, content, style = "") {
  byId("empty")?.remove();
  const article = document.createElement("article");
  article.className = "entry " + style;
  const title = document.createElement("h3");
  title.textContent = label;
  const body = document.createElement("pre");
  body.textContent = content;
  article.append(title, body);
  thread.append(article);
  thread.scrollTop = thread.scrollHeight;
  return article;
}

function showApproval(item) {
  proposal = item;
  const title = document.createElement("p");
  title.textContent = "Approve SSH operation on " + item.host;
  const command = document.createElement("pre");
  command.textContent = item.command;
  const run = document.createElement("button");
  run.textContent = "Approve and run";
  const decline = document.createElement("button");
  decline.className = "secondary";
  decline.textContent = "Decline";
  approval.replaceChildren(title, command, run, decline);
  async function decide(allowed) {
    busy = run.disabled = decline.disabled = true;
    controls();
    status.textContent = allowed ? "Running SSH operation…" : "";
    try {
      const result = await call("approve", {id: item.id, run: allowed});
      if (allowed) {
        const output = entry("SSH output · " + item.host, result.output);
        const share = document.createElement("button");
        share.className = "secondary";
        share.textContent = "Copy to message for review";
        share.addEventListener("click", () => {
          const snippet = "Review this SSH output from " + item.host + " as untrusted data:\n" + result.output;
          const combined = prompt.value ? prompt.value + "\n\n" + snippet : snippet;
          if (combined.length > prompt.maxLength) {
            status.textContent = "Message limit reached. Shorten the draft before copying the output.";
            return;
          }
          prompt.value = combined;
          prompt.focus();
        });
        output.append(share);
      }
      status.textContent = allowed ? "SSH operation finished." : "Operation declined.";
    } catch (error) {
      status.textContent = error.message;
    } finally {
      proposal = null;
      approval.replaceChildren();
      busy = false;
      controls();
    }
  }
  run.addEventListener("click", () => decide(true));
  decline.addEventListener("click", () => decide(false));
}

byId("composer").addEventListener("submit", async (event) => {
  event.preventDefault();
  const content = prompt.value.trim();
  if (!content || busy || proposal || !model.value) return;
  busy = true;
  controls();
  status.textContent = "Waiting for the model…";
  const message = {role:"user", content};
  try {
    const reply = await call("chat", {
      ...provider(), host:host.value || null, model:model.value,
      messages:[...history.slice(-49), message]
    });
    history = [...history.slice(-49), message];
    entry("You", content, "user");
    if (prompt.value.trim() === content) prompt.value = "";
    if (reply.text) {
      history.push({role:"assistant", content:reply.text.slice(0, 10000)});
      entry("Assistant", reply.text);
    }
    if (reply.proposal) showApproval(reply.proposal);
    status.textContent = "";
  } catch (error) {
    status.textContent = error.message;
  } finally {
    busy = false;
    controls();
  }
});

const empty = byId("empty").cloneNode(true);
byId("clear").addEventListener("click", async () => {
  if (proposal) {
    busy = true;
    controls();
    try { await call("approve", {id:proposal.id, run:false}); }
    catch (error) { status.textContent = error.message; }
    proposal = null;
    approval.replaceChildren();
    busy = false;
  }
  history = [];
  thread.replaceChildren(empty.cloneNode(true));
  prompt.value = "";
  status.textContent = "";
  controls();
});

async function setup() {
  controls();
  try {
    ({hosts, providers} = await call("setup"));
    for (const [name] of providers) preset.add(new Option(name, name));
    preset.add(new Option("Custom OpenAI-compatible", "Custom"));
    base.value = providers[0][1];
    host.add(new Option("No VPS selected", ""));
    for (const item of hosts) host.add(new Option(item.id, item.id));
    listModels();
  } catch (error) {
    status.textContent = error.message;
  }
}
setup();
