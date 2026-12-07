(() => {
  const REPO = "tyrchen/rect-rs";
  const LANG_STORAGE_KEY = "rect-rs-lang";

  const I18N = {
    en: {
      meta: {
        title: "rect-rs — Declarative macOS Multi-Window Layout CLI",
        description:
          "Declarative, daemonless, agent-first macOS multi-window layout CLI written in Rust. Tile, center, 2D DSL, profiles, presets, JSON feedback loop, and instant undo.",
      },
      common: {
        copy: "Copy",
        copied: "Copied",
      },
      nav: {
        install: "Install",
        release: "Release",
        usage: "Usage",
        config: "Profiles & Presets",
        agents: "Agent Loop",
      },
      hero: {
        pill: "macOS · Pure Rust · Developer ID Signed",
        title:
          "Declarative macOS<br />multi-window layouts<br />in one command.",
        lead:
          "<strong>rect-rs</strong> is a daemonless, zero-SIP, agent-first CLI for arranging macOS application windows. Describe horizontal ratios, 2D grids, profiles, and multi-screen presets — inspect actual vs. requested coordinates in JSON, or roll back with one-shot <code>undo</code>.",
        ctaDownload: "Download Latest Release",
        ctaGuide: "Read Quick Start",
      },
      demo: {
        tabTri: "3-Way Equal",
        tabCenter: "Center 50%",
        tabDsl: "2D Grid DSL",
        tabSolo: "Centered Solo",
        metaAuto33: "33.3% · auto",
        metaAuto25: "25% · auto",
        metaCenter50: "50% · centered",
        metaLeft60: "60% · left pane",
        metaRight50: "40% × 50%",
        metaEmpty20: "20% empty",
        metaFocus60: "60% · focused",
      },
      features: {
        f1Title: "Rectangle-Grade Reliability",
        f1Body:
          "RAII <code>AXEnhancedUserInterface</code> guard prevents Chrome, Electron, and Firefox snap-back (auto-skipped when VoiceOver or Switch Control is active), paired with dynamic <code>sizeFirst</code> cross-screen moves and <code>BestEffort</code> bounds clamping.",
        f2Title: "Profiles & Multi-Screen Presets",
        f2Body:
          "Define reusable <code>[profiles.&lt;name&gt;]</code> (such as <code>strict</code>, <code>reflow</code>, <code>auto-launch</code>, or <code>compact</code>) and <code>[presets.&lt;name&gt;]</code> in TOML. Capture your current desktop into a preset in one command.",
        f3Title: "Agent-First JSON Closed Loop",
        f3Body:
          "<code>inspect --json</code> &rarr; <code>--dry-run --json</code> &rarr; <code>apply --spec - --json</code> &rarr; <code>undo --json</code>. Reports exact <code>requested</code>, <code>actual</code>, and <code>delta</code> for min-width and character-cell apps.",
        f4Title: "Zero Daemon, Zero SIP",
        f4Body:
          "Single signed native Rust binary with millisecond cold start. No menu bar app, no background process, no SIP disabled — runs on standard macOS Accessibility APIs.",
      },
      release: {
        heading: "Latest Release",
        sub: "Signed macOS binaries built with hardened runtime and Developer ID Application certificate.",
        loading: "Loading latest release...",
        publishedPrefix: "Published ",
        fallbackDate: "See GitHub Releases for latest signed binaries",
        notesHeading: "Release Notes",
        viewAll: "View all releases on GitHub →",
        fetching: "Fetching latest release details from GitHub...",
        fallbackBody:
          "Visit https://github.com/tyrchen/rect-rs/releases to download signed macOS binaries and checksums.",
        defaultBody:
          "Signed macOS binaries for Apple Silicon, Intel, and Universal macOS.",
        assetUniversal: "Universal macOS (Apple Silicon + Intel)",
        assetArm64: "Apple Silicon (arm64)",
        assetX64: "Intel macOS (x86_64)",
        assetSha: "SHA-256 Checksums",
      },
      install: {
        heading: "Install & First-Time Setup",
        step1Title: "1. Install the signed macOS binary",
        step1Body:
          "Downloads the matching signed release tarball, verifies its SHA-256 checksum and code signature, and installs to <code>~/.local/bin/rect-rs</code>.",
        fromSource: "Or build from source with Rust 2024:",
        step2Title: "2. Grant Accessibility permission",
        step2Body:
          "macOS requires Accessibility permission for your terminal app (Ghostty, iTerm2, Terminal, Warp, etc.) to move other applications' windows.",
        step2Tip:
          "Go to <strong>System Settings &rarr; Privacy &amp; Security &rarr; Accessibility</strong> and toggle your terminal app on.",
        step2Code: `# Verify permission (triggers macOS Settings prompt if needed)
rect-rs doctor --prompt

# Generate starter ~/.config/rect-rs/config.toml
rect-rs config init`,
      },
      usage: {
        heading: "Everyday Commands",
        card1Title: "Horizontal Tiling & Center Focus",
        card2Title: "2D Layouts, Selectors & Undo",
        refTitle: "Command & Flag Reference",
        colCmd: "Command",
        colDesc: "Description",
        alias: "alias",
        cmdDoctor:
          "Check Accessibility trust, displays, assistive-tech flags, and config path.",
        cmdInspect:
          "List displays and open windows on the current Space in AX top-left coordinates.",
        cmdTile:
          "Arrange windows left-to-right with <code>%</code>, <code>px</code>, weights, or <code>_</code> placeholders.",
        cmdCenter: "Center one window with optional flanking apps.",
        cmdApply:
          "Apply arbitrary 2D or multi-screen JSON specs or compact DSL expressions.",
        cmdPreset:
          "Invoke a preset; also supports <code>list</code>, <code>show</code>, <code>capture</code>, <code>delete</code>.",
        cmdProfile: "Inspect configured profiles and active defaults.",
        cmdUndo: "Restore window frames from the 20-step snapshot stack.",
        code1: `# Equal 3-column split (left to right)
rect-rs tile chrome ghostty axon

# Center Ghostty at 50%; Chrome & Safari split remaining 50%
rect-rs tile chrome ghostty:50% safari

# Equivalent weight syntax (1 : 2 : 1)
rect-rs tile chrome:1 ghostty:2 safari:1

# Center sugar (compiles to the same Layout IR)
rect-rs center ghostty 50% --sides chrome safari

# Empty placeholder \`_\`: center Ghostty at 60% alone
rect-rs tile _ ghostty:60% _`,
        code2: `# Compact 2D DSL: \`|\` = horizontal row, \`/\` = vertical col
rect-rs apply --dsl 'ghostty:60% | (chrome / safari)'

# Target specific window by Z-order, title regex, or CGWindowID
rect-rs tile 'chrome[title~="GitHub"]' ghostty:50% 'chrome#2'
rect-rs tile id:70880 ghostty

# Preview without moving windows
rect-rs tile chrome ghostty axon --dry-run --json

# Roll back the last 1 (or N) layouts
rect-rs undo
rect-rs undo --steps 2`,
      },
      config: {
        heading:
          "Profiles &amp; Presets (<code>~/.config/rect-rs/config.toml</code>)",
        sub:
          "Configure missing-window policies (<code>keep-slot</code>, <code>reflow</code>, <code>launch</code>, <code>error</code>), spacing, and target displays globally, per profile, or per preset. Precedence: <strong>CLI flags &gt; Preset / Spec &gt; Profile &gt; [defaults]</strong>.",
        sampleTitle: "Sample Configuration",
        workflowTitle: "Working with Profiles & Presets",
        tip:
          "<strong>Tip:</strong> Set <code>RECT_RS_CONFIG</code> or pass <code>--config /path/to/config.toml</code> to swap configs across projects or scripts.",
        code: `# List configured profiles & presets
rect-rs profile list
rect-rs preset list

# Invoke preset via short alias \`p\`
rect-rs p focus-term

# Override a preset's profile on the fly
rect-rs p focus-term --profile strict --dry-run

# Reverse-capture your current screen into a preset
rect-rs preset capture my-desk --profile reflow

# Delete a saved preset
rect-rs preset delete my-desk`,
      },
      agents: {
        heading: "Built for AI Agents",
        sub:
          'Every command supports <code>--json</code> and clean stderr-only diagnostics. Pair with the bundled <a href="https://github.com/tyrchen/rect-rs/blob/master/skills/rect-rs/SKILL.md" target="_blank" rel="noopener"><code>skills/rect-rs/SKILL.md</code></a> so your coding agent can arrange windows reliably.',
        code: `# 1. Observe open windows & displays
rect-rs inspect --json

# 2. Apply a 2D JSON spec over stdin (zero shell-quoting ambiguity)
rect-rs apply --spec - --json <<'EOF'
{
  "screen": "main",
  "gap": 8,
  "profile": "reflow",
  "layout": {
    "direction": "row",
    "children": [
      { "app": "ghostty", "size": "60%" },
      {
        "direction": "col",
        "children": [
          { "app": "chrome" },
          { "app": "safari" }
        ]
      }
    ]
  }
}
EOF`,
      },
      footer: {
        copy: "rect-rs · MIT License · Built by Tyr Chen",
        repo: "Repository",
        releases: "Releases",
        issues: "Issues",
      },
    },

    zh: {
      meta: {
        title: "rect-rs — 基于 Rust 的 macOS 声明式多窗口布局 CLI",
        description:
          "纯 Rust 编写的无常驻、免关 SIP、面向 Agent 与终端用户的 macOS 声明式多窗口布局 CLI：支持横向比例、二维网格 DSL、Profiles / Presets、JSON 观测预演闭环与一键 Undo。",
      },
      common: {
        copy: "复制",
        copied: "已复制",
      },
      nav: {
        install: "安装",
        release: "最新版本",
        usage: "使用指南",
        config: "Profile 与 Preset",
        agents: "Agent 集成",
      },
      hero: {
        pill: "macOS · 纯 Rust · Developer ID 已签名",
        title: "一条命令，<br />声明式编排 macOS<br />多应用窗口布局。",
        lead:
          "<strong>rect-rs</strong> 是一款无后台常驻、无需关闭 SIP、面向终端用户与 AI Agent 的 macOS 窗口布局 CLI。支持横向比例、二维网格、Profile 策略与多屏 Preset，全程支持 JSON 观测与偏差回报，并可一键 <code>undo</code> 还原。",
        ctaDownload: "下载最新版本",
        ctaGuide: "快速上手",
      },
      demo: {
        tabTri: "三等分",
        tabCenter: "居中 50%",
        tabDsl: "二维网格 DSL",
        tabSolo: "单窗居中留白",
        metaAuto33: "33.3% · 自动平分",
        metaAuto25: "25% · 自动平分",
        metaCenter50: "50% · 居中主窗",
        metaLeft60: "60% · 左侧主区",
        metaRight50: "40% × 50%",
        metaEmpty20: "20% 留白",
        metaFocus60: "60% · 专注居中",
      },
      features: {
        f1Title: "Rectangle 级调窗稳定性",
        f1Body:
          "内置 RAII <code>AXEnhancedUserInterface</code> 守卫，避免 Chrome / Electron / Firefox 回弹抖动（开启 VoiceOver 或切换控制时自动跳过），结合跨屏动态 <code>sizeFirst</code> 顺序与 <code>BestEffort</code> 防出屏校验。",
        f2Title: "Profile 与多屏 Preset",
        f2Body:
          "在 TOML 配置文件中按需定义可复用的 <code>[profiles.&lt;name&gt;]</code>（如 <code>strict</code>、<code>reflow</code>、<code>auto-launch</code>、<code>compact</code>）及单屏/多屏 <code>[presets.&lt;name&gt;]</code>，还支持一条命令反向抓取当前屏幕。",
        f3Title: "Agent-First JSON 完整闭环",
        f3Body:
          "<code>inspect --json</code> &rarr; <code>--dry-run --json</code> &rarr; <code>apply --spec - --json</code> &rarr; <code>undo --json</code>。如实回报 <code>requested</code>、<code>actual</code> 与 <code>delta</code>，清晰感知最小宽度与字符网格偏差。",
        f4Title: "零常驻、零侵入、免关 SIP",
        f4Body:
          "单个已签名原生 Rust 二进制，毫秒级冷启动。无菜单栏常驻进程、不接管日常桌面交互、不依赖需关闭 SIP 的私有 API。",
      },
      release: {
        heading: "最新发布（Latest Release）",
        sub: "基于 Developer ID Application 证书与 Hardened Runtime 签名的 macOS 二进制包。",
        loading: "正在获取最新版本...",
        publishedPrefix: "发布于 ",
        fallbackDate: "请前往 GitHub Releases 查看最新签名发布包",
        notesHeading: "版本说明",
        viewAll: "在 GitHub 查看全部版本 →",
        fetching: "正在从 GitHub 拉取最新版本信息...",
        fallbackBody:
          "请访问 https://github.com/tyrchen/rect-rs/releases 下载已签名的 macOS 二进制与校验和。",
        defaultBody:
          "提供 Apple Silicon、Intel 与 Universal 三种已签名 macOS 发布包。",
        assetUniversal: "macOS 通用包（Apple Silicon + Intel）",
        assetArm64: "Apple Silicon（M1 / M2 / M3 / M4）",
        assetX64: "Intel macOS（x86_64）",
        assetSha: "SHA-256 校验文件",
      },
      install: {
        heading: "安装与首次授权",
        step1Title: "1. 一键安装已签名 macOS 二进制",
        step1Body:
          "自动下载匹配当前架构的签名压缩包、校验 SHA-256 与代码签名，并安装至 <code>~/.local/bin/rect-rs</code>。",
        fromSource: "或通过 Rust 2024 从源码编译安装：",
        step2Title: "2. 授予 macOS 辅助功能权限",
        step2Body:
          "macOS 需要为你的宿主终端应用（如 Ghostty、iTerm2、Terminal、Warp 等）开启辅助功能权限，才能移动其他应用的窗口。",
        step2Tip:
          "打开 <strong>系统设置 &rarr; 隐私与安全性 &rarr; 辅助功能</strong>，勾选你所使用的终端应用。",
        step2Code: `# 检查辅助功能权限（未授权时自动弹出系统设置提示）
rect-rs doctor --prompt

# 生成带示例 Profile / Preset 的默认配置 ~/.config/rect-rs/config.toml
rect-rs config init`,
      },
      usage: {
        heading: "常用命令",
        card1Title: "横向排布与居中聚焦",
        card2Title: "二维布局、窗口选择与一键回滚",
        refTitle: "命令速查表",
        colCmd: "命令",
        colDesc: "说明",
        alias: "短别名",
        cmdDoctor: "检查辅助功能权限、显示器数量、辅助技术状态与配置文件路径。",
        cmdInspect: "以统一 AX 左上角坐标系列出所有显示器与当前 Space 的窗口。",
        cmdTile:
          "从左到右横向排布窗口，支持 <code>%</code>、<code>px</code>、权重及 <code>_</code> 留白占位符。",
        cmdCenter: "将指定窗口居中并按需在两侧对称排布其他应用。",
        cmdApply: "通过 JSON Spec（文件或 stdin）或紧凑二维 DSL 执行任意嵌套或多屏布局。",
        cmdPreset:
          "执行预设布局，同时支持 <code>list</code>、<code>show</code>、<code>capture</code>、<code>delete</code>。",
        cmdProfile: "列出或查看配置好的 Profile 策略与默认设置。",
        cmdUndo: "从最近 20 步快照栈一键恢复历史窗口位置与尺寸。",
        code1: `# 三等分：从左到右均分 Chrome / Ghostty / Axon
rect-rs tile chrome ghostty axon

# 混合比例：Ghostty 居中占 50%，Chrome 和 Safari 平分两侧剩余空间
rect-rs tile chrome ghostty:50% safari

# 等价权重写法（1 : 2 : 1）
rect-rs tile chrome:1 ghostty:2 safari:1

# 居中聚焦语法糖（编译到同一套 Layout IR）
rect-rs center ghostty 50% --sides chrome safari

# 留白占位符 \`_\`：Ghostty 单独居中占 60%
rect-rs tile _ ghostty:60% _`,
        code2: `# 紧凑二维 DSL：\`|\` 为横向切分，\`/\` 为纵向切分
rect-rs apply --dsl 'ghostty:60% | (chrome / safari)'

# 按 Z-order 序号、标题正则或 CGWindowID 精确选窗
rect-rs tile 'chrome[title~="GitHub"]' ghostty:50% 'chrome#2'
rect-rs tile id:70880 ghostty

# 预演目标坐标，不实际移动窗口
rect-rs tile chrome ghostty axon --dry-run --json

# 回滚最近 1 步（或 N 步）布局操作
rect-rs undo
rect-rs undo --steps 2`,
      },
      config: {
        heading:
          "Profile 与 Preset 配置（<code>~/.config/rect-rs/config.toml</code>）",
        sub:
          "可在全局默认、Profile 或单个 Preset 中自由配置缺窗策略（<code>keep-slot</code> / <code>reflow</code> / <code>launch</code> / <code>error</code>）、间距与目标屏幕。生效优先级：<strong>命令行参数 &gt; Preset / Spec &gt; Profile &gt; [defaults]</strong>。",
        sampleTitle: "配置示例",
        workflowTitle: "Profile 与 Preset 日常操作",
        tip:
          "<strong>提示：</strong> 可通过环境变量 <code>RECT_RS_CONFIG</code> 或 <code>--config /path/to/config.toml</code> 在不同项目或脚本间切换配置文件。",
        code: `# 查看已配置的 Profile 与 Preset
rect-rs profile list
rect-rs preset list

# 使用短别名 \`p\` 一键切换布局
rect-rs p focus-term

# 执行 Preset 时临时切换为其他 Profile 并预演
rect-rs p focus-term --profile strict --dry-run

# 从当前屏幕窗口排布反推比例并保存为新 Preset
rect-rs preset capture my-desk --profile reflow

# 删除指定 Preset
rect-rs preset delete my-desk`,
      },
      agents: {
        heading: "为 AI Agent 原生设计",
        sub:
          '所有命令均支持 <code>--json</code> 输出，诊断日志严格输出至 stderr。搭配仓库内置的 <a href="https://github.com/tyrchen/rect-rs/blob/master/skills/rect-rs/SKILL.md" target="_blank" rel="noopener"><code>skills/rect-rs/SKILL.md</code></a> 即可让 Coding Agent 稳定可靠地编排多窗口桌面。',
        code: `# 1. 观测当前所有显示器与窗口
rect-rs inspect --json

# 2. 通过 stdin 传入 JSON Spec 执行二维布局（零转义歧义）
rect-rs apply --spec - --json <<'EOF'
{
  "screen": "main",
  "gap": 8,
  "profile": "reflow",
  "layout": {
    "direction": "row",
    "children": [
      { "app": "ghostty", "size": "60%" },
      {
        "direction": "col",
        "children": [
          { "app": "chrome" },
          { "app": "safari" }
        ]
      }
    ]
  }
}
EOF`,
      },
      footer: {
        copy: "rect-rs · MIT 协议 · 由 Tyr Chen 构建",
        repo: "源码仓库",
        releases: "版本发布",
        issues: "问题反馈",
      },
    },
  };

  let currentLang = detectInitialLang();
  let currentDemo = "tri";
  let cachedRelease = null;

  function detectInitialLang() {
    try {
      const params = new URLSearchParams(window.location.search);
      const q = (params.get("lang") || "").toLowerCase();
      if (q === "zh" || q === "en") return q;
    } catch (_) {}

    try {
      const saved = window.localStorage.getItem(LANG_STORAGE_KEY);
      if (saved === "zh" || saved === "en") return saved;
    } catch (_) {}

    const langs =
      Array.isArray(navigator.languages) && navigator.languages.length > 0
        ? navigator.languages
        : [navigator.language || "en"];

    // Default to Chinese only when the user's primary preferred language is Chinese; otherwise English.
    const primary = String(langs[0] || "en").toLowerCase();
    return primary.startsWith("zh") ? "zh" : "en";
  }

  function getNested(obj, path) {
    return path.split(".").reduce((acc, part) => (acc ? acc[part] : undefined), obj);
  }

  function t(path) {
    return getNested(I18N[currentLang], path) ?? getNested(I18N.en, path) ?? path;
  }

  function applyLanguage(lang, persist) {
    currentLang = lang === "zh" ? "zh" : "en";
    if (persist) {
      try {
        window.localStorage.setItem(LANG_STORAGE_KEY, currentLang);
      } catch (_) {}
    }

    document.documentElement.lang = currentLang === "zh" ? "zh-Hans" : "en";
    document.title = t("meta.title");
    const descMeta = document.querySelector('meta[name="description"]');
    if (descMeta) descMeta.setAttribute("content", t("meta.description"));

    document.querySelectorAll(".lang-btn").forEach((btn) => {
      btn.classList.toggle("active", btn.getAttribute("data-lang") === currentLang);
    });

    document.querySelectorAll("[data-i18n]").forEach((el) => {
      const key = el.getAttribute("data-i18n");
      if (key) el.textContent = t(key);
    });

    document.querySelectorAll("[data-i18n-html]").forEach((el) => {
      const key = el.getAttribute("data-i18n-html");
      if (key) el.innerHTML = t(key);
    });

    const codeMappings = [
      ["install-step2-code", "install.step2Code"],
      ["usage-code-1", "usage.code1"],
      ["usage-code-2", "usage.code2"],
      ["config-code", "config.code"],
      ["agents-code", "agents.code"],
    ];
    for (const [id, key] of codeMappings) {
      const el = document.getElementById(id);
      if (el) el.textContent = t(key);
    }

    renderDemo(currentDemo);
    if (cachedRelease) {
      renderRelease(cachedRelease);
    }
  }

  function buildDemos() {
    return {
      tri: {
        command: "rect-rs tile chrome ghostty axon",
        cols: "1fr 1fr 1fr",
        tiles: [
          { cls: "tile-chrome", title: "Google Chrome", meta: t("demo.metaAuto33") },
          { cls: "tile-ghostty", title: "Ghostty", meta: t("demo.metaAuto33") },
          { cls: "tile-axon", title: "Axon", meta: t("demo.metaAuto33") },
        ],
      },
      center: {
        command: "rect-rs tile chrome ghostty:50% safari",
        cols: "1fr 2fr 1fr",
        tiles: [
          { cls: "tile-chrome", title: "Google Chrome", meta: t("demo.metaAuto25") },
          { cls: "tile-ghostty", title: "Ghostty", meta: t("demo.metaCenter50") },
          { cls: "tile-safari", title: "Safari", meta: t("demo.metaAuto25") },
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
          { cls: "tile-empty", title: "_", meta: t("demo.metaEmpty20") },
          { cls: "tile-ghostty", title: "Ghostty", meta: t("demo.metaFocus60") },
          { cls: "tile-empty", title: "_", meta: t("demo.metaEmpty20") },
        ],
      },
    };
  }

  function renderDemo(key) {
    currentDemo = key;
    const demo = buildDemos()[key];
    const stage = document.getElementById("demo-stage");
    const cmd = document.getElementById("demo-command");
    const copyBtn = document.getElementById("demo-copy");
    if (!demo || !stage || !cmd || !copyBtn) return;

    cmd.textContent = demo.command;
    copyBtn.setAttribute("data-copy", demo.command);
    stage.style.gridTemplateColumns = demo.cols;
    stage.innerHTML = "";

    if (demo.nested) {
      const left = createTile("tile-ghostty", "Ghostty", t("demo.metaLeft60"));
      const right = document.createElement("div");
      right.style.display = "grid";
      right.style.gridTemplateRows = "1fr 1fr";
      right.style.gap = "8px";
      right.appendChild(createTile("tile-chrome", "Google Chrome", t("demo.metaRight50")));
      right.appendChild(createTile("tile-safari", "Safari", t("demo.metaRight50")));
      stage.appendChild(left);
      stage.appendChild(right);
      return;
    }

    for (const tile of demo.tiles) {
      stage.appendChild(createTile(tile.cls, tile.title, tile.meta));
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

  document.querySelectorAll(".lang-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      applyLanguage(btn.getAttribute("data-lang"), true);
    });
  });

  document.querySelectorAll(".copy-btn").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const text = btn.getAttribute("data-copy") || "";
      try {
        await navigator.clipboard.writeText(text);
        btn.textContent = t("common.copied");
        setTimeout(() => {
          btn.textContent = t("common.copy");
        }, 1500);
      } catch (_) {}
    });
  });

  function formatBytes(bytes) {
    if (!Number.isFinite(bytes) || bytes <= 0) return "";
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  }

  function describeAsset(name) {
    if (name.includes("universal-apple-darwin")) return t("release.assetUniversal");
    if (name.includes("aarch64-apple-darwin")) return t("release.assetArm64");
    if (name.includes("x86_64-apple-darwin")) return t("release.assetX64");
    if (name.includes("SHA256SUMS")) return t("release.assetSha");
    return name;
  }

  function renderRelease(rel) {
    const tagEl = document.getElementById("release-tag");
    const dateEl = document.getElementById("release-date");
    const nameEl = document.getElementById("release-name");
    const urlEl = document.getElementById("release-url");
    const bodyEl = document.getElementById("release-body");
    const assetsEl = document.getElementById("release-assets");

    if (tagEl) tagEl.textContent = rel.tag_name || "latest";
    if (dateEl && rel.published_at) {
      const dt = new Date(rel.published_at);
      dateEl.textContent = `${t("release.publishedPrefix")}${dt.toISOString().slice(0, 10)}`;
    }
    if (nameEl) nameEl.textContent = rel.name || rel.tag_name || t("release.notesHeading");
    if (urlEl && rel.html_url) urlEl.href = rel.html_url;
    if (bodyEl) {
      bodyEl.textContent = (rel.body && rel.body.trim()) || t("release.defaultBody");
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
  }

  async function loadLatestRelease() {
    const dateEl = document.getElementById("release-date");
    const bodyEl = document.getElementById("release-body");

    try {
      const res = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`, {
        headers: { Accept: "application/vnd.github+json" },
      });
      if (!res.ok) throw new Error(`GitHub API returned ${res.status}`);
      cachedRelease = await res.json();
      renderRelease(cachedRelease);
    } catch (_) {
      if (dateEl) dateEl.textContent = t("release.fallbackDate");
      if (bodyEl) bodyEl.textContent = t("release.fallbackBody");
    }
  }

  applyLanguage(currentLang, false);
  loadLatestRelease();
})();
