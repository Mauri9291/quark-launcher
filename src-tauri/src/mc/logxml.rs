//! La config de logs oficial (la que corrige Log4Shell) hace que Minecraft escriba eventos XML
//! de log4j. Esto los convierte en líneas legibles: `[HH:MM:SS] [hilo/NIVEL]: mensaje`.

#[derive(Default)]
pub struct LogXml {
    buf: Option<String>,
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}=\"");
    let start = tag.find(&key)? + key.len();
    let end = tag[start..].find('"')? + start;
    Some(&tag[start..end])
}

fn cdata(s: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}><![CDATA[");
    let start = s.find(&open)? + open.len();
    let end = s[start..].find("]]>")? + start;
    Some(s[start..end].to_string())
}

fn clock(ms: u64) -> String {
    use chrono::TimeZone;
    match chrono::Local.timestamp_millis_opt(ms as i64) {
        chrono::LocalResult::Single(t) => t.format("%H:%M:%S").to_string(),
        _ => String::new(),
    }
}

impl LogXml {
    /// Recibe una línea cruda; devuelve las líneas listas para mostrar (puede ser ninguna).
    pub fn push(&mut self, line: &str) -> Vec<String> {
        let trimmed = line.trim_start();
        if self.buf.is_none() {
            if trimmed.starts_with("<log4j:Event") {
                self.buf = Some(String::new());
            } else {
                return vec![line.to_string()];
            }
        }
        let buf = self.buf.as_mut().unwrap();
        buf.push_str(line);
        buf.push('\n');
        if !trimmed.starts_with("</log4j:Event>") {
            return Vec::new();
        }
        let ev = self.buf.take().unwrap();
        let head_end = ev.find('>').unwrap_or(ev.len());
        let head = &ev[..head_end];
        let level = attr(head, "level").unwrap_or("INFO");
        let thread = attr(head, "thread").unwrap_or("?");
        let time = attr(head, "timestamp").and_then(|t| t.parse().ok()).map(clock).unwrap_or_default();
        let msg = cdata(&ev, "log4j:Message").unwrap_or_default();
        let mut out: Vec<String> = Vec::new();
        let mut lines = msg.lines();
        out.push(format!("[{time}] [{thread}/{level}]: {}", lines.next().unwrap_or("")));
        out.extend(lines.map(String::from));
        if let Some(t) = cdata(&ev, "log4j:Throwable") {
            out.extend(t.lines().filter(|l| !l.is_empty()).map(String::from));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convierte_evento_xml() {
        let mut p = LogXml::default();
        assert!(p.push(r#"<log4j:Event logger="fzz" timestamp="1796095281516" level="INFO" thread="Render thread">"#).is_empty());
        assert!(p.push("  <log4j:Message><![CDATA[Setting user: Player]]></log4j:Message>").is_empty());
        let out = p.push("</log4j:Event>");
        assert_eq!(out.len(), 1);
        assert!(out[0].ends_with("[Render thread/INFO]: Setting user: Player"), "{}", out[0]);
        assert_eq!(p.push("texto suelto"), vec!["texto suelto".to_string()]);
    }

    #[test]
    fn incluye_la_excepcion() {
        let mut p = LogXml::default();
        p.push(r#"<log4j:Event logger="x" timestamp="0" level="ERROR" thread="Download-2">"#);
        p.push("<log4j:Message><![CDATA[Failed]]></log4j:Message>");
        p.push("<log4j:Throwable><![CDATA[java.lang.RuntimeException: boom");
        p.push("\tat a.b(C.java:1)");
        p.push("]]></log4j:Throwable>");
        let out = p.push("</log4j:Event>");
        assert_eq!(out.len(), 3);
        assert!(out[0].contains("[Download-2/ERROR]: Failed"));
        assert_eq!(out[1], "java.lang.RuntimeException: boom");
    }
}
