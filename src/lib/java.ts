// Textos y opciones de Java, compartidos entre los ajustes del perfil y los generales.
// Los textos son getters: se leen en el idioma elegido en cada momento.
import type { JavaPreset, JavaSource } from "./api";
import { t } from "./i18n.svelte";

export const SOURCE_ORDER: JavaSource[] = ["mojang", "temurin", "zulu", "graalvm", "path"];

const info = (es: [string, string], en: [string, string]) => ({
  get label() {
    return t(es[0], en[0]);
  },
  get desc() {
    return t(es[1], en[1]);
  },
});

export const SOURCE_INFO: Record<JavaSource, { label: string; desc: string }> = {
  mojang: info(["Mojang (recomendado)", "El mismo que usa el launcher oficial. Se baja solo."], ["Mojang (recommended)", "The same one the official launcher uses. Downloads by itself."]),
  temurin: info(["Eclipse Temurin", "OpenJDK de Eclipse Adoptium, el más usado por la comunidad."], ["Eclipse Temurin", "OpenJDK from Eclipse Adoptium, the community's favourite."]),
  zulu: info(["Azul Zulu", "OpenJDK de Azul, el que usa la app de Modrinth."], ["Azul Zulu", "OpenJDK from Azul, the one the Modrinth app uses."]),
  graalvm: info(["GraalVM Community", "Compilador más agresivo: con muchos mods a veces rinde más. Pesa ~300 MB."], ["GraalVM Community", "A more aggressive compiler: with many mods it sometimes performs better. ~300 MB."]),
  path: info(["Instalado en la PC", "Un Java que ya tengas instalado."], ["Installed on this PC", "A Java you already have installed."]),
};

export function presets(): [JavaPreset, string][] {
  return [
    ["basic", t("Básico", "Basic")],
    ["balanced", t("Equilibrado", "Balanced")],
    ["optimized", t("Optimizado", "Optimized")],
  ];
}

export const PRESET_DESC: Record<JavaPreset, string> = {
  get basic() {
    return t("Solo la memoria. Para descartar problemas o armar todo con tus argumentos.", "Memory only. To rule out problems or build everything with your own arguments.");
  },
  get balanced() {
    return t("Lo mismo que usa el launcher oficial. Recomendado si no sabés cuál elegir.", "The same as the official launcher. Recommended if you're not sure.");
  },
  get optimized() {
    return t("Pausas más cortas con muchos mods (menos tirones). Arranca reservando la mitad de la RAM.", "Shorter pauses with many mods (less stutter). Starts by reserving half the RAM.");
  },
};

export const RAM_MIN = 1024;
export const RAM_MAX = 16384;

export const gb = (mb: number) => `${(mb / 1024).toFixed(1).replace(".0", "")} GB`;
