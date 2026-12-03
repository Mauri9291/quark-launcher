// Idioma de la interfaz. Cada texto se escribe con los dos idiomas juntos donde se usa:
// t("Iniciar sesión", "Sign in"). Así no hay claves sueltas ni traducciones que falten.

export type Lang = "es" | "en";

export const i18n = $state<{ lang: Lang }>({ lang: "es" });

/** El texto en el idioma elegido. Reactivo: al cambiar el idioma, se vuelve a dibujar. */
export function t(es: string, en: string): string {
  return i18n.lang === "en" ? en : es;
}

/** "Hace {n} días" con plural: t2(n, ["día", "días"], ["day", "days"]). */
export function plural(n: number, es: [string, string], en: [string, string]): string {
  const [one, many] = i18n.lang === "en" ? en : es;
  return n === 1 ? one : many;
}
