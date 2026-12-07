(() => {
  const REPO = "tyrchen/rect-rs";

  const DEMOS = {
    tri: {
      command: "rect-rs tile chrome ghostty axon",
      cols: "1fr 1fr 1fr",
      tiles: [
        { cls: "tile-chrome", title: "Google Chrome", meta: "33.3% · auto" },
        { cls: "tile-ghostty", title: "Ghostty", meta: "33.3% · auto" },
        { cls: "tile-axon", title: "Axon", meta: "33.3% · auto" },
      ],
    },
    center: {
      command: "rect-rs tile chrome ghostty:50% safari",
      cols: "1fr 2fr 1fr",
      tiles: [
        { cls: "tile-chrome", title: "Google Chrome", meta: "25% · auto" },
        { cls: "tile-ghostty", title: "Ghostty", meta: "50% · centered" },
        { cls: "tile-safari", title: "Safari", meta: "25% · auto" },
      ],
    },
    dsl: {
      command: "rect-rs apply --dsl 'ghostty:60% | (chrome / safari)'",
      cols: "3fr 2fr",
      nested: true,
    },
    solo: {
      command: "rect-rs tile _ ghostty:60% _",
      cols: "1fr 3fr 1fr",
      tiles: [
        { cls: "tile-empty", title: "_", meta: "20% empty" },
        { cls: "tile-ghostty", title: "Ghostty", meta: "60% · focused" },
        { cls: "tile-empty", title: "_", meta: "20% empty" },
      ],
    },
  };

  function renderDemo(key) {
    const demo = DEMOS[key];
    const stage = document.getElementById("demo-stage");
    const cmd = document.getElementById("demo-command");
    const copyBtn = document.getElementById("demo-copy");
    if (!demo || !stage || !cmd || !copyBtn) return;

    cmd.textContent = demo.command;
    copyBtn.setAttribute("data-copy", demo.command);
    stage.style.gridTemplateColumns = demo.cols;
    stage.innerHTML = "";

    if (demo.nested) {
      const left = createTile("tile-ghostty", "Ghostty", "60% · left pane");
      const right = document.createElement("div");
      right.style.display = "grid";
      right.style.gridTemplateRows = "1fr 1fr";
      right.style.gap = "8px";
      right.appendChild(createTile("tile-chrome", "Google Chrome", "40% × 50%"));
      right.appendChild(createTile("tile-safari", "Safari", "40% × 50%"));
      stage.appendChild(left);
      stage.appendChild(right);
      return;
    }

    for (const t of demo.tiles) {
      stage.appendChild(createTile(t.cls, t.title, t.meta));
    }
  }

  function createTile(cls, title, meta) {
    const el = document.createElement("div");
    el.className = `tile ${cls}`;
    if (cls === "tile-empty") {
      el.textContent = `${title} (${meta})`;
      return el;
    }
    const head = document.createElement("div");
    head.className = "tile-title";
    head.textContent = title;
    const sub = document.createElement("div");
    sub.className = "tile-meta";
    sub.textContent = meta;
    el.appendChild(head);
    el.appendChild(sub);
    return el;
  }

  document.querySelectorAll(".tab").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll(".tab").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      renderDemo(btn.getAttribute("data-demo"));
    });
  });

  document.querySelectorAll(".copy-btn").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const text = btn.getAttribute("data-copy") || "";
      try {
        await navigator.clipboard.writeText(text);
        const orig = btn.textContent;
        btn.textContent = "Copied";
        setTimeout(() => {
          btn.textContent = orig;
        }, 1500);
      } catch (_) {
        // Clipboard unavailable in restricted contexts
      }
    });
  });

  function formatBytes(bytes) {
    if (!Number.isFinite(bytes) || bytes <= 0) return "";
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  }

  function describeAsset(name) {
    if (name.includes("universal-apple-darwin")) {
      return "Universal macOS (Apple Silicon + Intel)";
    }
    if (name.includes("aarch64-apple-darwin")) {
      return "Apple Silicon (arm64)";
    }
    if (name.includes("x86_64-apple-darwin")) {
      return "Intel macOS (x86_64)";
    }
    if (name.includes("SHA256SUMS")) {
      return "SHA-256 Checksums";
    }
    return name;
  }

  async function loadLatestRelease() {
    const tagEl = document.getElementById("release-tag");
    const dateEl = document.getElementById("release-date");
    const nameEl = document.getElementById("release-name");
    const urlEl = document.getElementById("release-url");
    const bodyEl = document.getElementById("release-body");
    const assetsEl = document.getElementById("release-assets");

    try {
      const res = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`, {
        headers: { Accept: "application/vnd.github+json" },
      });
      if (!res.ok) {
        throw new Error(`GitHub API returned ${res.status}`);
      }
      const rel = await res.json();

      if (tagEl) tagEl.textContent = rel.tag_name || "latest";
      if (dateEl && rel.published_at) {
        const dt = new Date(rel.published_at);
        dateEl.textContent = `Published ${dt.toISOString().slice(0, 10)}`;
      }
      if (nameEl) nameEl.textContent = rel.name || rel.tag_name || "Release Notes";
      if (urlEl && rel.html_url) urlEl.href = rel.html_url;
      if (bodyEl) {
        bodyEl.textContent =
          (rel.body && rel.body.trim()) ||
          "Signed macOS binaries for Apple Silicon, Intel, and Universal macOS.";
      }

      if (assetsEl && Array.isArray(rel.assets) && rel.assets.length > 0) {
        const order = [
          "universal-apple-darwin",
          "aarch64-apple-darwin",
          "x86_64-apple-darwin",
          "SHA256SUMS",
        ];
        const sorted = [...rel.assets].sort((a, b) => {
          const ia = order.findIndex((k) => a.name.includes(k));
          const ib = order.findIndex((k) => b.name.includes(k));
          return (ia === -1 ? 99 : ia) - (ib === -1 ? 99 : ib);
        });

        assetsEl.innerHTML = "";
        for (const asset of sorted) {
          const a = document.createElement("a");
          a.className = "asset-card";
          a.href = asset.browser_download_url;
          a.target = "_blank";
          a.rel = "noopener";

          const title = document.createElement("span");
          title.className = "asset-title";
          title.textContent = describeAsset(asset.name);

          const sub = document.createElement("span");
          sub.className = "asset-sub";
          const sz = formatBytes(asset.size);
          sub.textContent = sz ? `${asset.name} (${sz})` : asset.name;

          a.appendChild(title);
          a.appendChild(sub);
          assetsEl.appendChild(a);
        }
      }
    } catch (_) {
      if (dateEl) dateEl.textContent = "See GitHub Releases for latest signed binaries";
      if (bodyEl) {
        bodyEl.textContent =
          "Visit https://github.com/tyrchen/rect-rs/releases to download signed macOS binaries and checksums.";
      }
    }
  }

  renderDemo("tri");
  loadLatestRelease();
})();
