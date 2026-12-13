/* Browser chrome logic. `window.ipc` is provided by the webview; the host
   calls `window.neu.render(state)` with a camelCase state snapshot. */
(function () {
  "use strict";

  var state = null;

  function send(command) {
    window.ipc.postMessage(JSON.stringify(command));
  }

  function el(id) {
    return document.getElementById(id);
  }

  function render() {
    if (!state) return;
    renderTabs();

    var active = (state.tabs || []).filter(function (tab) {
      return tab.id === state.active;
    })[0];
    el("back").disabled = !active || !active.can_go_back;
    el("forward").disabled = !active || !active.can_go_forward;

    var address = el("address");
    if (document.activeElement !== address) {
      address.value = state.url || "";
    }

    var shieldsBtn = el("shields");
    shieldsBtn.className = state.shields ? "b s" : "b";
    shieldsBtn.title = "Shields " + (state.shields ? "up" : "down")
      + (state.level ? " \u00b7 " + state.level : "")
      + (state.blockScripts ? " \u00b7 scripts blocked" : "")
      + (state.blockFingerprinting ? " \u00b7 fingerprinting blocked" : "");
    el("chipLabel").textContent =
      state.mode + " \u00b7 " + state.tabs.length + (state.tabs.length === 1 ? " tab" : " tabs");
    el("chip").className = state.tabs.length > 3 ? "chip o" : "chip";
  }

  function renderTabs() {
    var strip = el("tabs");
    strip.textContent = "";
    state.tabs.forEach(function (tab) {
      var node = document.createElement("button");
      node.className = "tab";
      node.setAttribute("role", "tab");
      node.setAttribute("aria-selected", tab.id === state.active ? "true" : "false");
      node.dataset.id = tab.id;

      var icon = document.createElement("i");
      node.appendChild(icon);

      var title = document.createElement("span");
      title.textContent = tab.title || tab.url || "New Tab";
      node.appendChild(title);

      if (state.tabs.length > 1) {
        var close = document.createElementNS("http://www.w3.org/2000/svg", "svg");
        close.innerHTML = '<use href="#xx"></use>';
        close.setAttribute("aria-label", "Close tab");
        close.addEventListener("click", function (event) {
          event.stopPropagation();
          send({ cmd: "closeTab", id: tab.id });
        });
        node.appendChild(close);
      }

      if (tab.loading) {
        var ld = document.createElement("div");
        ld.className = "ld";
        ld.appendChild(document.createElement("b"));
        node.appendChild(ld);
      }

      node.addEventListener("click", function () {
        send({ cmd: "selectTab", id: tab.id });
      });
      strip.appendChild(node);
    });
  }

  window.neu = {
    render: function (next) {
      state = next;
      render();
    }
  };

  el("back").addEventListener("click", function () { send({ cmd: "back" }); });
  el("forward").addEventListener("click", function () { send({ cmd: "forward" }); });
  el("reload").addEventListener("click", function () { send({ cmd: "reload" }); });

  el("address").addEventListener("keydown", function (event) {
    if (event.key === "Enter") {
      send({ cmd: "navigate", url: el("address").value.trim() });
      el("address").blur();
    } else if (event.key === "Escape") {
      el("address").blur();
      render();
    }
  });

  el("shields").addEventListener("click", function () {
    send({ cmd: "toggleShields", enabled: !(state && state.shields) });
  });

  el("newtab").addEventListener("click", function () {
    send({ cmd: "newTab", url: null });
  });

  var menu = el("menu");
  var scrim = el("scrim");

  function setMenu(open) {
    menu.hidden = !open;
    scrim.hidden = !open;
    el("menubtn").setAttribute("aria-expanded", open ? "true" : "false");
    send({ cmd: "menu", open: open });
  }

  el("menubtn").addEventListener("click", function () {
    setMenu(menu.hidden);
  });
  scrim.addEventListener("click", function () {
    setMenu(false);
  });
  document.addEventListener("keydown", function (event) {
    if (event.key === "Escape" && !menu.hidden) setMenu(false);
  });

  el("chip").addEventListener("click", function () {
    send({ cmd: "open", page: "resources" });
  });

  Array.prototype.forEach.call(menu.querySelectorAll("button[data-cmd]"), function (button) {
    button.addEventListener("click", function () {
      setMenu(false);
      var spec = button.dataset.cmd.split(":");
      if (spec[0] === "open") {
        send({ cmd: "open", page: spec[1] });
      } else {
        send({ cmd: spec[0] });
      }
    });
  });

  send({ cmd: "ready" });
})();
