const el = (id) => document.getElementById(id);
const terminal = new Set(["completed", "cancelled", "failed", "interrupted"]);
let setup;
let review;
let catalog = [];
let active = null;
let stream;
let shownStatus;
let latestWork = "";
let selection = 0;
let interactive = false;
let sending = false;
const workStages = {
  queued: "Waiting for the VPS worker…", planning: "Planning the run…",
  working: "BUD is working…", delegated: "Waiting for BUD to start…",
  interrupting: "Follow-up received. Switching at the next safe step…"
};

async function api(path, data) {
  const options = data === undefined ? {} : {
    method: "POST", headers: {"Content-Type": "application/json"}, body: JSON.stringify(data)
  };
  const response = await fetch("/api/" + path, options);
  const body = await response.json().catch(() => ({}));
  if (!response.ok) {
    if (response.status === 401 && path !== "login") signedOut();
    throw new Error(body.error || "Request failed.");
  }
  return body;
}

function signedOut() {
  document.dispatchEvent(new Event("bud-signed-out"));
  stream?.close();
  stream = undefined;
  active = null;
  selection++;
  el("thread").replaceChildren();
  el("runs").replaceChildren();
  el("prompt").value = "";
  el("password").value = "";
  el("desk").hidden = true;
  el("login-view").hidden = false;
}

async function signedIn() {
  setup = await api("setup");
  const settings = await api("settings");
  if (setup.native) await loadReview();
  el("review-banner").hidden = !setup.native;
  el("login-view").hidden = true;
  el("desk").hidden = false;
  el("provider").replaceChildren(...setup.providers.map(p => new Option(p.name, p.id)));
  if (setup.providers.some(provider => provider.id === settings.provider)) el("provider").value = settings.provider;
  el("project-field").hidden = !settings.projects;
  el("free").checked = el("provider").value === "kilo" && !settings.model;
  newRun(false);
  const id = new URL(location.href).searchParams.get("run");
  loadModels(settings.model);
  if (id) await viewRun(id);
  else await listRuns();
}

async function loadReview() {
  renderReview(await api("command-review"));
}

function renderReview(status) {
  review = status;
  el("review-status").textContent = `Background reviewer ${status.enabled ? "on" : "off"} · ${status.rules} rules · ${status.saved} saved blocks`;
  el("review-toggle").textContent = status.enabled ? "Disable background reviewer" : "Enable background reviewer";
}

el("review-toggle").addEventListener("click", async () => {
  if (!review) return;
  const button = el("review-toggle");
  button.disabled = true;
  try {
    renderReview(await api("command-review", {enabled: !review.enabled}));
  } catch (error) {
    notice(error.message);
  } finally {
    button.disabled = false;
  }
});

el("login").addEventListener("submit", async (event) => {
  event.preventDefault();
  const button = event.submitter;
  button.disabled = true;
  el("login-status").textContent = "Signing in…";
  try {
    await api("login", {email: el("email").value, password: el("password").value});
    el("password").value = "";
    el("login-status").textContent = "";
    await signedIn();
  } catch (error) {
    el("login-status").textContent = error.message;
  } finally {
    button.disabled = false;
  }
});
el("logout").addEventListener("click", async () => {
  try {
    await api("logout", {});
    signedOut();
  } catch (error) {
    notice(error.message);
  }
});
function notice(message) { el("status").textContent = message; }

async function loadModels(preferred) {
  const id = el("provider").value;
  const priorModel = typeof preferred === "string" ? preferred : el("model").value;
  el("fetch").disabled = true;
  el("provider").disabled = true;
  catalog = [];
  renderModels(priorModel);
  el("catalog").textContent = "Fetching models…";
  try {
    catalog = (await api("models/" + encodeURIComponent(id))).models;
    renderModels(priorModel);
  } catch (error) {
    el("catalog").textContent = error.message;
  } finally {
    el("fetch").disabled = false;
    el("provider").disabled = false;
  }
}

function renderModels(previous = el("model").value) {
  const search = el("search").value.trim().toLowerCase();
  const matches = catalog.filter((m) => (!el("free").checked || m.free) &&
    (!el("tools").checked || m.tools === true) && (m.id + " " + m.name).toLowerCase().includes(search));
  el("model").replaceChildren(new Option(matches.length ? "Select a model" : "No matching models", ""));
  for (const m of matches) {
    const label = [m.id, m.free ? "Free" : "", m.tools ? "Tools" : ""].filter(Boolean).join(" · ");
    el("model").add(new Option(label, m.id));
  }
  if (previous && !matches.some(m => m.id === previous)) {
    el("model").add(new Option(previous + " (selected)", previous));
  }
  if (previous) el("model").value = previous;
  el("catalog").textContent = matches.length + " of " + catalog.length + " models";
  updateComposer();
}

el("provider").addEventListener("change", () => {
  el("free").checked = el("provider").value === "kilo";
  loadModels("");
});
el("fetch").addEventListener("click", loadModels);
el("model").addEventListener("change", () => {
  updateComposer();
  if (el("model").value) el("model-settings").close();
});
for (const button of el("starters").querySelectorAll("button")) {
  button.addEventListener("click", () => {
    el("prompt").value = button.dataset.prompt;
    el("prompt").focus();
  });
}
for (const control of ["search", "free", "tools"]) {
  el(control).addEventListener("input", () => renderModels());
}

function entry(label, content, style = "") {
  const article = document.createElement("article");
  article.className = "entry " + style;
  const heading = document.createElement("h3");
  heading.textContent = label;
  const body = document.createElement("pre");
  body.textContent = content;
  article.append(heading, body);
  el("thread").append(article);
  el("thread").scrollTop = el("thread").scrollHeight;
  return article;
}

async function listRuns() {
  const {runs} = await api("runs");
  const buttons = runs.map((run) => {
    const button = document.createElement("button");
    button.className = "secondary run-item";
    const title = document.createElement("span");
    title.textContent = run.prompt;
    button.append(title);
    button.title = run.prompt;
    button.setAttribute("aria-current", String(run.id === active));
    const status = document.createElement("small");
    status.textContent = run.status.replaceAll("_", " ");
    button.append(status);
    button.addEventListener("click", () => viewRun(run.id).catch(error => notice(error.message)));
    return button;
  });
  el("runs").replaceChildren(...buttons);
}

function sidebar(open) {
  el("desk").classList.toggle("sidebar-open", open);
  el("sidebar-toggle").setAttribute("aria-expanded", String(open));
}
el("sidebar-toggle").addEventListener("click", () => sidebar(!el("desk").classList.contains("sidebar-open")));
el("pick-model").addEventListener("click", () => {
  el("model-settings").showModal();
  el("model").focus();
});

function updateComposer() {
  const interrupt = active && ["planning", "working", "interrupting"].includes(shownStatus);
  el("send").disabled = sending || (active ? !interactive : !el("model").value);
  el("send").textContent = interrupt ? "Interrupt & send" : "↑";
  el("send").setAttribute("aria-label", interrupt ? "Interrupt and send follow-up" : "Send message");
  el("send").classList.toggle("interrupt", Boolean(interrupt));
  el("prompt").placeholder = interrupt ? "Send BUD a suggestion or follow-up…" : active ? "Follow up with BUD…" : "Message BUD…";
  el("pick-model").textContent = el("model").value || "Select model";
}

function setStatus(run) {
  shownStatus = run.status;
  interactive = run.interactive;
  el("run-working").hidden = !workStages[run.status];
  el("work-label").textContent = (run.status === "working" && latestWork) || workStages[run.status] || "";
  el("composer").hidden = !interactive;
  updateComposer();
  el("context").textContent = [run.model, run.room, run.project, run.status.replaceAll("_", " ")].filter(Boolean).join(" · ");
  const pending = run.status === "waiting_approval" && ["codex", "bud"].includes(run.approval?.worker);
  el("approval").hidden = !pending;
  const native = run.approval?.worker === "bud";
  el("approval-question").textContent = native
    ? run.project ? "Allow BUD to edit this project and run isolated development checks?"
      : "Allow BUD to work in a fresh workspace and run isolated development checks?"
    : "Approve this Codex task in a fresh VPS workspace?";
  el("approval-task").textContent = pending ? [
    run.approval.instruction,
    run.project ? (native ? "Writable project: " : "VPS project (read-only): ") + run.project : "",
    run.artifact ? "Artifact: " + run.artifact.url + "\nSHA-256: " + run.artifact.sha256 : ""
  ].filter(Boolean).join("\n\n") : "";
  el("resume").hidden = run.status !== "paused";
  el("resume-note").hidden = run.status !== "paused";
  el("cancel").hidden = terminal.has(run.status) || run.status === "waiting_approval";
}
async function refreshState(id, generation) {
  const run = await api("runs/" + id);
  if (generation !== selection) return;
  const changed = shownStatus !== run.status;
  setStatus(run);
  if (changed) await listRuns();
}

async function viewRun(id) {
  const generation = ++selection;
  stream?.close();
  const run = await api("runs/" + id);
  if (generation !== selection) return;
  if (active !== id) el("prompt").value = "";
  active = id;
  const url = new URL(location.href);
  url.searchParams.set("run", id);
  history.replaceState(null, "", url);
  el("title").textContent = "Run activity";
  shownStatus = null;
  latestWork = "";
  el("desk").classList.remove("new-chat");
  sidebar(false);
  el("welcome").hidden = true;
  el("starters").hidden = true;
  el("run-options").hidden = true;
  for (const field of el("run-options").querySelectorAll("input")) field.disabled = true;
  el("pick-model").hidden = true;
  el("thread").hidden = false;
  el("thread").replaceChildren();
  entry("Your prompt", run.prompt, "user");
  setStatus(run);
  notice("");
  const events = new EventSource("/api/runs/" + id + "/events");
  stream = events;
  const stateEvents = new Set(["queued", "planning", "working", "delegation", "approved", "paused", "resumed", "delegated", "answer", "completed", "failed", "interrupted", "cancelled", "owner"]);
  let draft;
  events.onmessage = (message) => {
    if (generation !== selection) return;
    const event = JSON.parse(message.data);
    if (event.kind === "response_delta") {
      draft ??= entry("BUD", "", "answer streaming");
      draft.querySelector("pre").append(event.body);
      el("thread").scrollTop = el("thread").scrollHeight;
      return;
    }
    if (["response_start", "progress", "answer", "phase", "owner", "cancelled", "paused", "failed", "interrupted"].includes(event.kind)) {
      draft?.remove();
      draft = undefined;
    }
    if (event.kind === "response_start") return;
    if (event.kind === "working") latestWork = "";
    if (["phase", "tool"].includes(event.kind)) latestWork = event.body;
    if (shownStatus === "working") el("work-label").textContent = latestWork || workStages.working;
    if (event.kind !== "phase") {
      const label = {commander:"BUD · Plan", supervisor:"Supervisor", progress:"BUD · Progress", blocked:"Action blocked", answer:"BUD · Result", delegation:"Approval requested", owner:"Your follow-up", tool:"Tool call"}[event.kind];
      entry(label || event.kind.replaceAll("_", " "), event.body, event.kind === "owner" ? "user" : event.kind);
    }
    if (event.kind === "blocked" && setup.native) loadReview().catch(() => {});
    if (stateEvents.has(event.kind)) {
      refreshState(id, generation).catch(error => notice(error.message));
    }
  };
  events.onopen = () => { if (generation === selection) notice(""); };
  events.onerror = () => {
    if (generation === selection) notice("Reconnecting to run activity…");
    refreshState(id, generation).catch(error => notice(error.message));
  };
  await listRuns();
}

function newRun(clearUrl = true) {
  if (setup?.native) api("skills").then(data => { skillData = data; displayRooms(); }).catch(() => {});
  selection++;
  active = null;
  stream?.close();
  if (clearUrl) {
    const url = new URL(location.href);
    url.searchParams.delete("run");
    history.replaceState(null, "", url);
  }
  shownStatus = null;
  latestWork = "";
  el("prompt").value = "";
  el("desk").classList.add("new-chat");
  sidebar(false);
  el("title").textContent = "New chat";
  el("context").textContent = "";
  el("welcome").hidden = false;
  el("starters").hidden = false;
  el("pick-model").hidden = false;
  el("run-options").hidden = false;
  for (const field of el("run-options").querySelectorAll("input")) field.disabled = false;
  el("run-working").hidden = true;
  el("approval").hidden = true;
  el("resume").hidden = true;
  el("resume-note").hidden = true;
  el("resume-note").value = "";
  el("cancel").hidden = true;
  el("composer").hidden = false;
  el("thread").replaceChildren();
  el("thread").hidden = true;
  updateComposer();
  notice("");
}

el("new").addEventListener("click", () => {
  newRun();
  listRuns().catch(error => notice(error.message));
});
el("refresh").addEventListener("click", () => listRuns().catch(error => notice(error.message)));
el("composer").addEventListener("submit", async (event) => {
  event.preventDefault();
  const prompt = el("prompt").value.trim();
  if (!prompt) return;
  const idBeforeSend = active;
  const generation = selection;
  sending = true;
  updateComposer();
  try {
    if (idBeforeSend) {
      await api("runs/" + idBeforeSend + "/followup", {message: prompt});
      if (generation === selection) {
        el("prompt").value = "";
        await refreshState(idBeforeSend, generation);
      }
      return;
    }
    const {id} = await api("runs", {
      provider: el("provider").value, model: el("model").value, project: el("project").value, room: el("run-room").value, artifact: el("artifact-url").value || el("artifact-sha").value ? {url:el("artifact-url").value, sha256:el("artifact-sha").value} : null, prompt: el("prompt").value
    });
    if (generation === selection) {
      el("prompt").value = "";
      await viewRun(id);
    }
  } catch (error) {
    notice(error.message);
  } finally {
    sending = false;
    updateComposer();
  }
});
for (const decision of ["approve", "decline", "cancel", "resume"]) {
  el(decision).addEventListener("click", async () => {
    if (!active) return;
    const id = active;
    const generation = selection;
    try {
      const input = {decision};
      if (decision === "resume") input.note = el("resume-note").value;
      await api("runs/" + id + "/decision", input);
      if (decision === "resume") el("resume-note").value = "";
      await refreshState(id, generation);
    } catch (error) {
      notice(error.message);
    }
  });
}

signedIn().catch(error => {
  signedOut();
  if (error.message !== "Sign in to continue") el("login-status").textContent = error.message;
});
