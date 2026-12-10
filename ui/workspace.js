let skillData = {skills: [], sources: []};
let agentData = {custom: []};

for (const button of document.querySelectorAll("[data-close]")) {
  button.addEventListener("click", () => el(button.dataset.close).close());
}

function options(select, items, empty, selected = "") {
  select.replaceChildren(new Option(empty, ""), ...items.map(item => new Option(item.name, item.id)));
  select.value = selected;
}

function displayRooms() {
  const rooms = new Set([...skillData.skills, ...skillData.sources].map(item => item.room).filter(Boolean));
  el("known-rooms").replaceChildren(...[...rooms].sort().map(room => new Option(room, room)));
}

function addSourceInput() {
  const row = document.createElement("fieldset");
  row.className = "source-row";
  row.innerHTML = `<label>Source type<select><option value="repo">Public GitHub repository</option><option value="file">Upload skill files or archives</option></select></label>
    <label data-url>Repository URL<input type="url" placeholder="https://github.com/owner/repo"></label>
    <label data-file hidden>Skill files<input type="file" accept=".md,.txt,.zip,.tar,.tar.gz,.tgz" multiple></label>
    <label>Room<input data-room list="known-rooms" maxlength="80" placeholder="All rooms"></label>
    <button type="button" class="secondary">Remove input</button>`;
  const type = row.querySelector("select");
  type.addEventListener("change", () => {
    row.querySelector("[data-url]").hidden = type.value !== "repo";
    row.querySelector("[data-file]").hidden = type.value !== "file";
  });
  row.querySelector("button").addEventListener("click", () => {
    row.remove();
    if (!el("source-inputs").children.length) addSourceInput();
  });
  el("source-inputs").append(row);
}

function fillSkill() {
  const item = skillData.skills.find(item => item.id === el("skill-id").value);
  for (const name of ["name", "room", "triggers", "instructions"]) el("skill-" + name).value = item?.[name] || "";
  el("skill-enabled").checked = item?.enabled ?? true;
}

function renderSkills(data, selected = el("skill-id").value) {
  skillData = data;
  options(el("skill-id"), data.skills, "New skill", selected);
  fillSkill();
  displayRooms();
  renderSources(data.sources);
}

function renderSources(sources) {
  el("saved-sources").replaceChildren(...sources.map(source => {
    const row = document.createElement("div");
    row.className = "saved-source";
    const info = document.createElement("div");
    const name = document.createElement("strong");
    name.textContent = source.name;
    const detail = document.createElement("small");
    detail.textContent = [source.room || "All rooms", `${source.count} skills`, source.enabled ? source.status : "Disabled"].join(" · ");
    info.append(name, detail);
    const toggle = document.createElement("button");
    toggle.type = "button";
    toggle.className = "secondary";
    toggle.textContent = source.enabled ? "Disable" : "Enable";
    toggle.addEventListener("click", async () => {
      toggle.disabled = true;
      try { renderSkills(await api("skill-sources", {id:source.id, room:source.room, enabled:!source.enabled})); }
      catch (error) { el("skills-status").textContent = error.message; }
      finally { toggle.disabled = false; }
    });
    row.append(info, toggle);
    return row;
  }));
}

function encodeFile(file) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result.split(",", 2)[1]);
    reader.onerror = () => reject(new Error("The selected file could not be read."));
    reader.readAsDataURL(file);
  });
}

el("add-source").addEventListener("click", addSourceInput);
el("show-skills").addEventListener("click", async () => {
  try {
    renderSkills(await api("skills"));
    if (!el("source-inputs").children.length) addSourceInput();
    el("skills-dialog").showModal();
  } catch (error) { notice(error.message); }
});
el("skill-id").addEventListener("change", fillSkill);
el("skill-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  const button = event.submitter;
  button.disabled = true;
  try {
    const payload = Object.fromEntries(["id", "name", "room", "triggers", "instructions"].map(name => [name, el("skill-" + name).value]));
    payload.enabled = el("skill-enabled").checked;
    renderSkills(await api("skills", payload));
    el("skills-status").textContent = "Skill saved on the VPS.";
  } catch (error) { el("skills-status").textContent = error.message; }
  finally { button.disabled = false; }
});
el("source-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  const button = event.submitter;
  button.disabled = true;
  let installed = 0;
  const errors = [];
  try {
    for (const row of el("source-inputs").children) {
      const room = row.querySelector("[data-room]").value;
      const url = row.querySelector("[data-url] input");
      const input = row.querySelector("[data-file] input");
      if (row.querySelector("select").value === "repo") {
        if (!url.value.trim()) continue;
        try {
          renderSkills(await api("skill-sources", {url:url.value.trim(), room}));
          url.value = "";
          installed++;
        } catch (error) { errors.push(error.message); }
      } else {
        for (const file of input.files) {
          try {
            if (file.size > 1024 * 1024) throw new Error(`${file.name} exceeds the 1 MiB upload limit.`);
            renderSkills(await api("skill-sources", {name:file.name, file:await encodeFile(file), room}));
            installed++;
          } catch (error) { errors.push(error.message); }
        }
        input.value = "";
      }
    }
    el("skills-status").textContent = [
      installed ? `${installed} source(s) saved. Repositories import in the background.` : "",
      ...errors
    ].filter(Boolean).join(" ") || "Enter a repository or select files.";
  } finally { button.disabled = false; }
});

function fillAgent() {
  const agent = agentData.custom.find(item => item.id === el("agent-id").value);
  el("agent-name").value = agent?.name || "";
  el("agent-prompt").value = agent?.prompt || "";
  el("agent-mode").value = agent?.mode || "on_request";
}

function renderAgents(data, selected = el("agent-id").value) {
  agentData = data;
  options(el("agent-id"), data.custom, "New sub-agent", selected);
  fillAgent();
  el("skills-supervisor-enabled").checked = data.skill_checker;
  el("command-checker-enabled").checked = data.command_checker;
  el("agent-builtins").elements["supervisor-model"].value = data.use_run_model ? "run" : "local";
}
el("show-agents").addEventListener("click", async () => {
  try {
    renderAgents(await api("agents"));
    el("agents-dialog").showModal();
  } catch (error) { notice(error.message); }
});
el("agent-id").addEventListener("change", fillAgent);
el("agent-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  const button = event.submitter;
  button.disabled = true;
  try {
    const data = Object.fromEntries(["id", "name", "prompt", "mode"].map(name => [name, el("agent-" + name).value]));
    renderAgents(await api("agents", data));
    el("agents-status").textContent = "Sub-agent saved on the VPS.";
  } catch (error) { el("agents-status").textContent = error.message; }
  finally { button.disabled = false; }
});
el("agent-builtins").addEventListener("submit", async (event) => {
  event.preventDefault();
  const button = event.submitter;
  button.disabled = true;
  try {
    await api("skill-supervisor", {enabled: el("skills-supervisor-enabled").checked,
      use_run_model: el("agent-builtins").elements["supervisor-model"].value === "run"});
    await api("command-review", {enabled: el("command-checker-enabled").checked});
    renderAgents(await api("agents"));
    if (setup.native) await loadReview();
    el("agents-status").textContent = "Built-in settings saved.";
  } catch (error) { el("agents-status").textContent = error.message; }
  finally { button.disabled = false; }
});


setInterval(async () => {
  if (!el("skills-dialog").open) return;
  try {
    const data = await api("skills");
    skillData.sources = data.sources;
    renderSources(data.sources);
    displayRooms();
  } catch {}
}, 10000);
