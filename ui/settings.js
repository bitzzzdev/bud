const dialog = el("settings");
let preferences;
const settingStatus = (message) => { el("settings-status").textContent = message; };
function providerFields() {
  const provider = preferences.providers.find(p => p.id === el("settings-provider").value);
  el("settings-base").value = provider.base;
  el("settings-key").value = "";
  el("settings-key").disabled = !preferences.can_save_keys;
  el("settings-key").placeholder = provider.has_key ? "Configured · enter to replace" : "No key set";
  el("settings-clear-key").checked = false;
}
async function refreshSettings() {
  preferences = await api("settings");
  const options = () => preferences.providers.map(p => new Option(p.name, p.id));
  el("settings-provider").replaceChildren(...options());
  el("settings-provider").value = el("provider").value;
  el("settings-default").replaceChildren(...options());
  el("settings-default").value = preferences.provider || el("provider").value;
  el("settings-model").value = preferences.model;
  el("settings-worker").replaceChildren(new Option("Disabled", ""), ...options());
  el("settings-worker").value = preferences.worker?.[0] || "";
  el("settings-worker-model").value = preferences.worker?.[1] || "";
  el("settings-origin").textContent = "Connected to " + preferences.origin;
  providerFields();
}
el("show-settings").addEventListener("click", async () => {
  try {
    await refreshSettings();
    dialog.showModal();
    settingStatus(preferences.can_save_keys ? "" : "Set BUD_SETTINGS_KEY on the server to enable API key storage.");
  } catch (error) { notice(error.message); }
});
el("close-settings").addEventListener("click", () => dialog.close());
dialog.addEventListener("close", () => { el("settings-key").value = ""; });
el("settings-provider").addEventListener("change", providerFields);
el("provider-settings").addEventListener("submit", async (event) => {
  event.preventDefault();
  const input = {base:el("settings-base").value};
  if (el("settings-clear-key").checked) input.api_key = "";
  else if (el("settings-key").value) input.api_key = el("settings-key").value;
  try {
    const id = el("settings-provider").value;
    await api("settings/" + encodeURIComponent(id), input);
    await refreshSettings();
    el("settings-provider").value = id;
    providerFields();
    settingStatus("Provider settings saved.");
    if (id === el("provider").value) loadModels();
  } catch (error) { settingStatus(error.message); }
});
el("defaults-settings").addEventListener("submit", async (event) => {
  event.preventDefault();
  try {
    await api("settings", {
      provider:el("settings-default").value, model:el("settings-model").value,
      worker_provider:el("settings-worker").value, worker_model:el("settings-worker-model").value
    });
    settingStatus("Model preferences saved.");
  } catch (error) { settingStatus(error.message); }
});
