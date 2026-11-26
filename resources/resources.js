/* Resources panel. The host calls `window.neu.render(state)` with the same
   snapshot the chrome gets; commands go back over IPC. */
(function () {
  "use strict";

  var state = null;

  var RULES = [
    ["freeze_idle", "Freeze tabs after 10 min"],
    ["throttle_background", "Throttle background tabs"],
    ["keep_audio", "Keep audio tabs at normal priority"],
    ["cull_over_ceiling", "Cull tabs when memory is over 1.5 GB"],
    ["cap_background", "Set memory ceiling for background tabs"]
  ];

  var TIERS = ["compact", "normal", "generous"];
  var TIER_LABEL = { compact: "Compact", normal: "Normal", generous: "Generous" };
  var LEVELS = ["low", "normal", "high"];
  var LEVEL_LABEL = { low: "Low", normal: "Normal", high: "High" };

  function send(command) {
    window.ipc.postMessage(JSON.stringify(command));
  }

  function el(id) {
    return document.getElementById(id);
  }

  function host(url) {
    try {
      return new URL(url).host;
    } catch (error) {
      return url;
    }
  }

  function select(label, options, labels, current, onChange) {
    var node = document.createElement("select");
    node.setAttribute("aria-label", label);
    options.forEach(function (value) {
      var option = document.createElement("option");
      option.value = value;
      option.textContent = labels[value];
      option.selected = value === current;
      node.appendChild(option);
    });
    node.addEventListener("change", function () {
      onChange(node.value);
    });
    return node;
  }

  function render() {
    if (!state) return;

    el("modeAuto").className = state.mode === "auto" ? "on" : "";
    el("modeManual").className = state.mode === "manual" ? "on" : "";
    el("autoNote").hidden = state.mode !== "auto";

    el("ceilingText").textContent = state.tabs.length + " open tabs";
    el("tabHeading").textContent = state.tabs.length + " open tabs";
    el("fill").style.width = Math.min(100, state.tabs.length * 12) + "%";
    el("warning").hidden = state.tabs.length < 4;
    el("warningText").textContent =
      "Tab memory is over the ceiling. " + (state.tabs.length - 1) + " idle tabs can be culled.";

    var rows = el("rows");
    rows.textContent = "";
    state.tabs.forEach(function (tab) {
      var row = document.createElement("div");
      row.className = "r" + (tab.frozen ? " fz" : "");

      var title = document.createElement("span");
      title.className = "t g";
      title.textContent = tab.title || tab.url;
      row.appendChild(title);

      var hostName = document.createElement("span");
      hostName.className = "h";
      hostName.textContent = host(tab.url || "");
      row.appendChild(hostName);

      // ponytail: per-tab bytes are not exposed by WebView2 without process
      // accounting, so this column stays a placeholder.
      var memory = document.createElement("span");
      memory.className = "m";
      memory.textContent = "—";
      row.appendChild(memory);

      row.appendChild(
        select("CPU priority", LEVELS, LEVEL_LABEL, tab.cpu, function (value) {
          send({ cmd: "setTabPriority", id: tab.id, kind: "cpu", level: value });
        })
      );
      row.appendChild(
        select("Memory tier", TIERS, TIER_LABEL, tab.tier, function (value) {
          send({ cmd: "setTabTier", id: tab.id, tier: value });
        })
      );
      row.appendChild(
        select("Network priority", LEVELS, LEVEL_LABEL, tab.net, function (value) {
          send({ cmd: "setTabPriority", id: tab.id, kind: "net", level: value });
        })
      );

      var freeze = document.createElement("button");
      freeze.className = "bt";
      freeze.textContent = tab.frozen ? "Thaw" : "Freeze now";
      freeze.addEventListener("click", function () {
        send({ cmd: "freezeTab", id: tab.id });
      });
      row.appendChild(freeze);

      var pin = document.createElement("input");
      pin.type = "checkbox";
      pin.checked = tab.pinned;
      pin.setAttribute("aria-label", "Pin " + (tab.title || tab.url));
      pin.addEventListener("change", function () {
        send({ cmd: "pinTab", id: tab.id, on: pin.checked });
      });
      row.appendChild(pin);

      rows.appendChild(row);
    });

    var rules = el("rules");
    rules.textContent = "";
    RULES.forEach(function (entry) {
      var label = document.createElement("label");
      label.className = "r";
      var text = document.createElement("span");
      text.className = "g";
      text.textContent = entry[1];
      label.appendChild(text);

      var box = document.createElement("input");
      box.type = "checkbox";
      box.checked = state.autoRules[entry[0]] !== false;
      box.addEventListener("change", function () {
        send({ cmd: "toggleAutoRule", rule: entry[0], on: box.checked });
      });
      label.appendChild(box);
      rules.appendChild(label);
    });
  }

  function toCamel(name) {
    return name.replace(/_([a-z])/g, function (_, letter) {
      return letter.toUpperCase();
    });
  }

  window.neu = {
    render: function (next) {
      state = next;
      render();
    }
  };

  Array.prototype.forEach.call(document.querySelectorAll(".sg button"), function (button) {
    button.addEventListener("click", function () {
      send({ cmd: "resourceMode", mode: button.dataset.mode });
    });
  });

  el("cull").addEventListener("click", function () {
    send({ cmd: "cullIdle" });
  });

  el("reset").addEventListener("click", function () {
    RULES.forEach(function (entry) {
      send({ cmd: "toggleAutoRule", rule: entry[0], on: true });
    });
    send({ cmd: "resourceMode", mode: "auto" });
  });

  send({ cmd: "ready" });
})();
