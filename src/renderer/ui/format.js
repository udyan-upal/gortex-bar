(function () {
  window.GX = window.GX || {};

  function compact(n) {
    const v = Number(n) || 0;
    if (v < 1000) return String(Math.round(v));
    if (v < 1_000_000) return Math.round(v / 1000) + "k";
    if (v < 10_000_000) return (v / 1_000_000).toFixed(2).replace(/\.?0+$/, "") + "M";
    return Math.round(v / 1_000_000) + "M";
  }

  function num(n) {
    return (Number(n) || 0).toLocaleString("en-US");
  }

  function bytes(n) {
    const v = Number(n) || 0;
    if (!v) return "—";
    const units = ["B", "KB", "MB", "GB"];
    let i = 0;
    let x = v;
    while (x >= 1024 && i < units.length - 1) {
      x /= 1024;
      i++;
    }
    return (i === 0 ? Math.round(x) : x.toFixed(x < 10 ? 1 : 0)) + " " + units[i];
  }

  function duration(sec) {
    const s = Math.max(0, Math.floor(Number(sec) || 0));
    if (s < 60) return s + "s";
    const m = Math.floor(s / 60);
    if (m < 60) return m + "m";
    const h = Math.floor(m / 60);
    if (h < 24) return h + "h " + (m % 60) + "m";
    const d = Math.floor(h / 24);
    return d + "d " + (h % 24) + "h";
  }

  function rel(iso) {
    if (!iso) return "—";
    const then = new Date(iso).getTime();
    if (!Number.isFinite(then)) return "—";
    const diff = Math.max(0, Date.now() - then);
    const mins = Math.floor(diff / 60000);
    if (mins < 1) return "just now";
    if (mins < 60) return mins + "m ago";
    const hours = Math.floor(mins / 60);
    if (hours < 24) return hours + "h ago";
    const days = Math.floor(hours / 24);
    if (days < 30) return days + "d ago";
    return new Date(then).toLocaleDateString("en-US", { month: "short", day: "numeric" });
  }

  function clock(ts) {
    return new Date(ts).toLocaleTimeString("en-US", { hour: "numeric", minute: "2-digit" });
  }

  function pct(v) {
    const n = Number(v) || 0;
    return (n >= 10 ? n.toFixed(1) : n.toFixed(2)) + "%";
  }

  function usd(v) {
    const n = Number(v) || 0;
    if (!n) return "$0.00";
    if (n < 1) return "$" + n.toFixed(2);
    if (n < 1000) return "$" + n.toFixed(2);
    return "$" + (n / 1000).toFixed(1) + "k";
  }

  const MODEL_WORDS = {
    claude: "Claude",
    gpt: "GPT",
    gemini: "Gemini",
    deepseek: "DeepSeek",
    glm: "GLM",
    llama: "Llama",
    mistral: "Mistral",
    qwen: "Qwen",
    o1: "O1",
    o3: "O3",
    o4: "O4",
  };

  function modelName(id) {
    if (!id) return "";
    return String(id)
      .split("-")
      .map((part) => {
        if (MODEL_WORDS[part]) return MODEL_WORDS[part];
        if (/^[a-z]/.test(part)) return part.charAt(0).toUpperCase() + part.slice(1);
        return part;
      })
      .join(" ")
      .replace(/\s+/g, " ");
  }

  function priceLabel(perMillion) {
    if (!perMillion) return "";
    if (Number.isInteger(perMillion)) return "$" + perMillion + "/M";
    return "$" + perMillion.toFixed(2) + "/M";
  }

  GX.format = { compact, num, bytes, duration, rel, clock, pct, usd, modelName, priceLabel };
})();
