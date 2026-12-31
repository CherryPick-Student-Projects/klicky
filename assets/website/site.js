// Progressive enhancement only. No analytics or storage; keyboard handling stays on tabs.
const platform = navigator.userAgentData?.platform || navigator.platform;
const unsupportedOS =
  /Android|iPhone|iPad|iPod|CrOS/i.test(navigator.userAgent) ||
  (/Mac/i.test(platform) && navigator.maxTouchPoints > 1);
const detectedOS = unsupportedOS
  ? null
  : /Win/i.test(platform)
    ? "windows"
    : /Mac/i.test(platform)
      ? "macos"
      : /Linux/i.test(platform)
        ? "linux"
        : null;

const osHint = document.getElementById("os-hint");
const tabSelectors = new Map();
for (const group of document.querySelectorAll("[data-tabs]")) {
  const panels = [...group.children].filter((child) => child.dataset.tabLabel);
  if (!panels.length) {
    continue;
  }
  const list = document.createElement("div");
  list.className = "install-tabs";
  list.setAttribute("role", "tablist");
  list.setAttribute("aria-label", group.dataset.tabs);
  const buttons = panels.map((panel) => {
    const button = document.createElement("button");
    button.type = "button";
    button.id = `${panel.id}-tab`;
    button.textContent = panel.dataset.tabLabel;
    button.setAttribute("role", "tab");
    button.setAttribute("aria-controls", panel.id);
    panel.setAttribute("role", "tabpanel");
    panel.setAttribute("aria-labelledby", button.id);
    panel.tabIndex = 0;
    list.append(button);
    return button;
  });
  const select = (index) => {
    panels.forEach((panel, i) => {
      panel.hidden = i !== index;
      buttons[i].setAttribute("aria-selected", String(i === index));
      buttons[i].tabIndex = i === index ? 0 : -1;
    });
    if (group.id === "install-platforms" && osHint) {
      osHint.textContent = `${panels[index].dataset.tabLabel} selected. You can choose another system or installation method.`;
    }
  };
  panels.forEach((panel, index) => {
    tabSelectors.set(panel, () => select(index));
  });
  buttons.forEach((button, index) => {
    button.addEventListener("click", () => select(index));
    button.addEventListener("keydown", (event) => {
      let next;
      if (event.key === "ArrowRight") {
        next = (index + 1) % buttons.length;
      } else if (event.key === "ArrowLeft") {
        next = (index - 1 + buttons.length) % buttons.length;
      } else if (event.key === "Home") {
        next = 0;
      } else if (event.key === "End") {
        next = buttons.length - 1;
      } else {
        return;
      }
      event.preventDefault();
      select(next);
      buttons[next].focus();
    });
  });
  group.prepend(list);
  group.classList.add("tabs-ready");
  const initial =
    group.id === "install-platforms" && detectedOS
      ? panels.findIndex((panel) => panel.id === `os-${detectedOS}`)
      : 0;
  select(Math.max(0, initial));
}

// Reveal tab panels and pack disclosures before scrolling to a fragment.
const revealFragment = () => {
  let id = location.hash.slice(1);
  try {
    id = decodeURIComponent(id);
  } catch {
    return;
  }
  const target = id && document.getElementById(id);
  let found = false;
  for (let node = target; node; node = node.parentElement) {
    const select = tabSelectors.get(node);
    if (select) {
      select();
      found = true;
    }
    if (node.matches("details.pack[hidden]")) {
      clearSoundFilters?.();
    }
    if (node.matches("details.pack") && !node.open) {
      node.open = true;
      found = true;
    }
  }
  if (found) {
    target.scrollIntoView();
  }
};
let clearSoundFilters;

const copyStatus = document.getElementById("copy-status");
let announcementTimer;
let latestCopy = 0;

const announceCopy = (message, request) => {
  if (!copyStatus || request !== latestCopy) {
    return;
  }
  window.clearTimeout(announcementTimer);
  copyStatus.textContent = "";
  // Give repeated messages a distinct live-region update.
  announcementTimer = window.setTimeout(() => {
    if (request === latestCopy) {
      copyStatus.textContent = message;
    }
  }, 60);
};

for (const button of document.querySelectorAll("[data-copy]")) {
  button.hidden = false;
  let labelTimer;
  const command = button.getAttribute("aria-label")?.replace(/^Copy\s+/i, "") || "Command";
  const setLabel = (label) => {
    button.textContent = label;
    button.setAttribute("aria-label", label + " " + command);
  };
  const copyCommand = async (request) => {
    const code = document.getElementById(button.dataset.copy);
    if (!code) {
      return;
    }
    try {
      await navigator.clipboard.writeText(code.textContent.trim());
      if (request !== latestCopy) {
        return;
      }
      setLabel("Copied");
      announceCopy(`${command} copied.`, request);
    } catch {
      if (request !== latestCopy) {
        return;
      }
      const selection = window.getSelection();
      const range = document.createRange();
      range.selectNodeContents(code);
      selection.removeAllRanges();
      selection.addRange(range);
      setLabel("Select & copy");
      announceCopy(`${command} selected. Use your browser's Copy command.`, request);
    }
    window.clearTimeout(labelTimer);
    labelTimer = window.setTimeout(() => {
      setLabel("Copy");
    }, 2200);
  };
  button.addEventListener("click", () => {
    const request = ++latestCopy;
    copyCommand(request).catch(() => {
      announceCopy("Copy unavailable. Select the command manually.", request);
    });
  });
}
// Start both operations in the click task. A browser may consume user
// activation for sharing, so a denied copy also gets a separate gesture.
const sharePreview = async (data) => {
  try {
    if (!navigator.share || (navigator.canShare && !navigator.canShare(data))) {
      return false;
    }
    await navigator.share(data);
    return true;
  } catch (error) {
    // Closing the sheet should leave the address bar alone.
    return error?.name === "AbortError";
  }
};

const copyPreview = async (url) => {
  try {
    await navigator.clipboard.writeText(url);
    return true;
  } catch {
    return false;
  }
};

for (const link of document.querySelectorAll(".preview-link")) {
  const variant = link.closest(".listen").querySelector(".variant").textContent.trim();
  let feedbackTimer;
  let hideRetryOnBlur = false;
  const retry = document.createElement("button");
  retry.type = "button";
  retry.className = "copy preview-copy";
  retry.textContent = "Copy link";
  retry.setAttribute("aria-label", "Copy link for " + variant);
  retry.hidden = true;
  link.after(retry);

  const finish = (request, url, copied, sheetHandled) => {
    if (request !== latestCopy) {
      return;
    }
    window.clearTimeout(feedbackTimer);
    link.classList.toggle("copied", copied);
    if (copied) {
      hideRetryOnBlur = document.activeElement === retry;
      retry.hidden = !hideRetryOnBlur;
      feedbackTimer = window.setTimeout(() => link.classList.remove("copied"), 2200);
      announceCopy("Preview link copied.", request);
      return;
    }
    retry.hidden = false;
    if (sheetHandled) {
      announceCopy("Use Copy link to copy the preview URL.", request);
      return;
    }
    try {
      if (location.href !== url) {
        history.pushState(null, "", url);
      }
      announceCopy("Copy the preview link from the address bar.", request);
    } catch {
      announceCopy("Use the preview link's context menu to copy its address.", request);
    }
  };

  retry.addEventListener("blur", () => {
    if (hideRetryOnBlur) {
      retry.hidden = true;
    }
  });
  const start = (nativeShare) => {
    hideRetryOnBlur = false;
    const request = ++latestCopy;
    const url = link.href;
    Promise.all([
      nativeShare && sharePreview({ title: "Klicky · " + variant, url }),
      copyPreview(url),
    ]).then(([sheetHandled, copied]) => {
      finish(request, url, copied, sheetHandled);
    }).catch(() => {
      announceCopy("Use the preview link's context menu to copy its address.", request);
    });
  };
  retry.addEventListener("click", () => start(false));
  link.addEventListener("click", (event) => {
    if (event.button !== 0 || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) {
      return;
    }
    event.preventDefault();
    start(true);
  });
}

const previews = [...document.querySelectorAll("audio")];
const players = [...document.querySelectorAll("audio, video")];
const soundRoom = document.getElementById("sounds");
const reflectPlayback = () =>
  soundRoom?.classList.toggle(
    "is-playing",
    previews.some((audio) => !audio.paused && !audio.ended),
  );
for (const player of players) {
  player.addEventListener("play", () => {
    for (const other of players) {
      if (other !== player) {
        other.pause();
      }
    }
    reflectPlayback();
  });
  player.addEventListener("pause", reflectPlayback);
  player.addEventListener("ended", reflectPlayback);
}

const soundFilters = document.querySelector(".sound-filters");
if (soundRoom && soundFilters) {
  const packSearch = soundFilters.querySelector("#sound-pack-search");
  const switchType = soundFilters.querySelector("#sound-switch-type");
  const resultCount = soundRoom.querySelector("#sound-results");
  const emptyState = soundRoom.querySelector("#sound-empty");
  const packs = [...soundRoom.querySelectorAll(".sound-grid > .pack")];

  const updateSoundFilters = () => {
    const query = packSearch.value.trim().toLowerCase();
    const type = switchType.value;
    let visible = 0;

    for (const pack of packs) {
      const nameMatches = pack.dataset.packName.includes(query);
      const typeMatches = type === "all" || pack.dataset.switchType === type;
      const matches = nameMatches && typeMatches;

      if (!matches) {
        for (const audio of pack.querySelectorAll("audio")) {
          if (!audio.paused && !audio.ended) {
            audio.pause();
          }
        }
        pack.open = false;
      }
      pack.hidden = !matches;
      visible += Number(matches);
    }

    resultCount.textContent = `Showing ${visible} of ${packs.length} packs`;
    emptyState.hidden = visible !== 0;
    reflectPlayback();
  };

  clearSoundFilters = () => {
    packSearch.value = "";
    switchType.value = "all";
    updateSoundFilters();
  };
  packSearch.addEventListener("input", updateSoundFilters);
  switchType.addEventListener("change", updateSoundFilters);
  soundFilters.hidden = false;
  updateSoundFilters();
}

revealFragment();
window.addEventListener("hashchange", revealFragment);

const contributorWindow = document.querySelector(".contributor-window");
if (contributorWindow && "ResizeObserver" in window && CSS.supports("selector(:has(a:focus-visible))")) {
  const track = contributorWindow.querySelector(".contributor-track");
  const portraits = track.querySelector(".contributor-faces");
  const repeat = portraits.cloneNode(true);
  repeat.setAttribute("aria-hidden", "true");
  for (const link of repeat.querySelectorAll("a")) {
    link.tabIndex = -1;
  }
  track.append(repeat);
  const resizePortraits = () => {
    const overflow = portraits.scrollWidth > contributorWindow.clientWidth;
    contributorWindow.classList.toggle("is-overflowing", overflow);
  };
  new ResizeObserver(resizePortraits).observe(contributorWindow);
}
