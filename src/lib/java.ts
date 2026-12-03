// Textos y opciones de Java, compartidos entre los ajustes del perfil y los generales.
import type { JavaPreset, JavaSource } from "./api";

export const SOURCE_ORDER: JavaSource[] = ["mojang", "temurin", "zulu", "graalvm", "path"];

export const SOURCE_INFO: Record<JavaSource, { label: string; desc: string }> = {
  mojang: { label: "Mojang (recomendado)", desc: "El mismo que usa el launcher oficial. Se baja solo." },
  temurin: { label: "Eclipse Temurin", desc: "OpenJDK de Eclipse Adoptium, el más usado por la comunidad." },
  zulu: { label: "Azul Zulu", desc: "OpenJDK de Azul, el que usa la app de Modrinth." },
  graalvm: { label: "GraalVM Community", desc: "Compilador más agresivo: con muchos mods a veces rinde más. Pesa ~300 MB." },
  path: { label: "Instalado en la PC", desc: "Un Java que ya tengas instalado." },
};

export const PRESETS: [JavaPreset, string][] = [["basic", "Básico"], ["balanced", "Equilibrado"], ["optimized", "Optimizado"]];

export const PRESET_DESC: Record<JavaPreset, string> = {
  basic: "Solo la memoria. Para descartar problemas o armar todo con tus argumentos.",
  balanced: "Lo mismo que usa el launcher oficial. Recomendado si no sabés cuál elegir.",
  optimized: "Pausas más cortas con muchos mods (menos tirones). Arranca reservando la mitad de la RAM.",
};

export const RAM_MIN = 1024;
export const RAM_MAX = 16384;

export const gb = (mb: number) => `${(mb / 1024).toFixed(1).replace(".0", "")} GB`;
