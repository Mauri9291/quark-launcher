// Línea Hadron — motor de acento ("haz").
// Extraído de Hadron v0.5.5 (src/lib/color.ts) y generalizado.
// Uso:
//   applyAccent(accentFromHex("#3ddc97"));            // acento fijo de la app
//   applyAccent(await accentFromImage(coverUrl));      // acento dinámico (portada, avatar, server)
// Las tres fuentes posibles, en orden de prioridad (como en Hadron):
//   1. dinámico (imagen)  2. color elegido por el usuario  3. acento de marca de la app

export interface AccentTheme {
  hex: string;
  rgb: [number, number, number];
  softText: string;        // --accent-text
  contrastOnAccent: string; // --accent-contrast
}

/** Acentos de marca de cada app de la línea. */
export const BRAND = {
  hadron: "#1ed760",
  parla: "#3ddc97",
  quark: "#7d93ff",
} as const;

export const DEFAULT_ACCENT: AccentTheme = accentFromHex(BRAND.hadron);

/** Escribe el acento en :root. Las transiciones de --t-accent hacen el fundido. */
export function applyAccent(a: AccentTheme, root: HTMLElement = document.documentElement): void {
  const [r, g, b] = a.rgb;
  root.style.setProperty("--accent", a.hex);
  root.style.setProperty("--accent-rgb", `${r}, ${g}, ${b}`);
  root.style.setProperty("--accent-glow", `rgba(${r}, ${g}, ${b}, 0.35)`);
  root.style.setProperty("--accent-text", a.softText);
  root.style.setProperty("--accent-contrast", a.contrastOnAccent);
}

export function accentFromHex(hexInput: string): AccentTheme {
  const clean = hexInput.trim().replace(/^#/, "");
  if (!/^[0-9a-fA-F]{6}$/.test(clean)) {
    return { hex: "#1ed760", rgb: [30, 215, 96], softText: "#b9fbc0", contrastOnAccent: "#06130b" };
  }
  const rgb: [number, number, number] = [
    parseInt(clean.slice(0, 2), 16),
    parseInt(clean.slice(2, 4), 16),
    parseInt(clean.slice(4, 6), 16),
  ];
  const [h, s] = rgbToHsl(...rgb);
  return {
    hex: `#${clean.toLowerCase()}`,
    rgb,
    softText: toHex(hslToRgb(h, clamp(s, 0.35, 0.9), 0.8)),
    contrastOnAccent: relativeLuminance(rgb) > 0.36 ? "#070b10" : "#f8fafc",
  };
}

/**
 * Saca el tono dominante "con color" de una imagen (ignora negros, blancos y grises),
 * y lo normaliza a saturación 0.62–0.92 y luminancia 0.54–0.66 para que siempre
 * brille sobre el vacío sin quemar. Imagen gris → acento plata neutro.
 */
export function accentFromImage(url: string, fallback: AccentTheme = DEFAULT_ACCENT): Promise<AccentTheme> {
  return new Promise((resolve) => {
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onerror = () => resolve(fallback);
    img.onload = () => {
      try {
        const size = 32;
        const canvas = document.createElement("canvas");
        canvas.width = canvas.height = size;
        const ctx = canvas.getContext("2d");
        if (!ctx) return resolve(fallback);
        ctx.drawImage(img, 0, 0, size, size);
        const { data } = ctx.getImageData(0, 0, size, size);

        const bins = 24;
        const wgt = new Float64Array(bins);
        const sin = new Float64Array(bins);
        const cos = new Float64Array(bins);
        const sat = new Float64Array(bins);
        const lum = new Float64Array(bins);
        let total = 0;

        for (let i = 0; i < data.length; i += 4) {
          if (data[i + 3] < 200) continue;
          const [h, s, l] = rgbToHsl(data[i], data[i + 1], data[i + 2]);
          if (l < 0.08 || l > 0.94 || s < 0.14) continue;
          const w = s * s * Math.max(0.25, 1 - Math.abs(l - 0.52) * 0.9);
          const bin = Math.min(bins - 1, Math.floor(h * bins));
          const rad = h * Math.PI * 2;
          wgt[bin] += w;
          sin[bin] += Math.sin(rad) * w;
          cos[bin] += Math.cos(rad) * w;
          sat[bin] += s * w;
          lum[bin] += l * w;
          total += w;
        }

        if (total < 0.5) {
          return resolve({ hex: "#cbd5e1", rgb: [203, 213, 225], softText: "#e2e8f0", contrastOnAccent: "#090d14" });
        }

        let best = 0;
        for (let b = 1; b < bins; b++) if (wgt[b] > wgt[best]) best = b;
        let hue = Math.atan2(sin[best], cos[best]) / (Math.PI * 2);
        if (hue < 0) hue += 1;
        const s = clamp((sat[best] / wgt[best]) * 1.1, 0.62, 0.92);
        const l = clamp(lum[best] / wgt[best], 0.54, 0.66);
        const rgb = hslToRgb(hue, s, l);
        resolve({
          hex: toHex(rgb),
          rgb,
          softText: toHex(hslToRgb(hue, Math.min(0.88, s), 0.84)),
          contrastOnAccent: relativeLuminance(rgb) > 0.36 ? "#06100a" : "#f8fafc",
        });
      } catch {
        resolve(fallback);
      }
    };
    img.src = url;
  });
}

// ---- utilidades -----------------------------------------------------------

// Declaración de función (no const): DEFAULT_ACCENT la usa al cargar el módulo.
function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}

function rgbToHsl(r: number, g: number, b: number): [number, number, number] {
  const rn = r / 255, gn = g / 255, bn = b / 255;
  const max = Math.max(rn, gn, bn), min = Math.min(rn, gn, bn);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h: number;
  if (max === rn) h = (gn - bn) / d + (gn < bn ? 6 : 0);
  else if (max === gn) h = (bn - rn) / d + 2;
  else h = (rn - gn) / d + 4;
  return [h / 6, s, l];
}

function hueToRgb(p: number, q: number, t: number): number {
  if (t < 0) t += 1;
  if (t > 1) t -= 1;
  if (t < 1 / 6) return p + (q - p) * 6 * t;
  if (t < 1 / 2) return q;
  if (t < 2 / 3) return p + (q - p) * (2 / 3 - t) * 6;
  return p;
}

function hslToRgb(h: number, s: number, l: number): [number, number, number] {
  if (s === 0) {
    const v = Math.round(l * 255);
    return [v, v, v];
  }
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
  const p = 2 * l - q;
  return [
    Math.round(hueToRgb(p, q, h + 1 / 3) * 255),
    Math.round(hueToRgb(p, q, h) * 255),
    Math.round(hueToRgb(p, q, h - 1 / 3) * 255),
  ];
}

function toHex([r, g, b]: [number, number, number]): string {
  return "#" + [r, g, b].map((n) => clamp(n, 0, 255).toString(16).padStart(2, "0")).join("");
}

function relativeLuminance([r, g, b]: [number, number, number]): number {
  const lin = [r, g, b].map((c) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  });
  return 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2];
}
