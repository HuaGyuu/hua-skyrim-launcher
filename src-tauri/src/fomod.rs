//! Minimal reader for a FOMOD `ModuleConfig.xml`.
//!
//! Integration packs ship a FOMOD installer that MO2 renders as a wizard: the
//! user walks through steps, picks options, and only the folders belonging to
//! the picked options are copied into `Data`. The launcher needs the same tree
//! so it can show an equivalent wizard, but the file is small and simple XML,
//! so a focused hand written reader is used instead of a full XML dependency.

use crate::model::{FomodConfig, FomodFileMapping, FomodGroup, FomodPlugin, FomodStep};

const MAX_CONFIG_BYTES: usize = 4_000_000;

/// Parses a `ModuleConfig.xml` payload. Returns `None` when the payload is not
/// usable, so the import falls back to the plain folder classification.
pub fn parse(bytes: &[u8]) -> Option<FomodConfig> {
    if bytes.is_empty() || bytes.len() > MAX_CONFIG_BYTES {
        return None;
    }
    let text = decode_xml(bytes);
    parse_text(text.trim_start_matches('\u{feff}'))
}

/// FOMOD Creation Tool writes `ModuleConfig.xml` as UTF-16LE with a BOM, while
/// other tools emit UTF-8. Accept both, plus BOM-less UTF-16, so a real
/// integration pack never silently falls back to the plain folder wizard.
fn decode_xml(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        return decode_utf16(&bytes[2..], true);
    }
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        return decode_utf16(&bytes[2..], false);
    }
    if bytes.len() >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF {
        return String::from_utf8_lossy(&bytes[3..]).into_owned();
    }
    // No BOM: a UTF-16 XML document starts with alternating zero bytes.
    let probe = &bytes[..bytes.len().min(64)];
    if probe.len() >= 4 {
        let (even_zero, odd_zero) = probe
            .iter()
            .enumerate()
            .fold((0usize, 0usize), |(even, odd), (index, byte)| {
                if *byte == 0 {
                    if index % 2 == 0 {
                        (even + 1, odd)
                    } else {
                        (even, odd + 1)
                    }
                } else {
                    (even, odd)
                }
            });
        if odd_zero > even_zero {
            return decode_utf16(bytes, true);
        }
        if even_zero > odd_zero {
            return decode_utf16(bytes, false);
        }
    }
    String::from_utf8_lossy(bytes).into_owned()
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| {
            if little_endian {
                u16::from_le_bytes([pair[0], pair[1]])
            } else {
                u16::from_be_bytes([pair[0], pair[1]])
            }
        })
        .collect();
    char::decode_utf16(units)
        .map(|unit| unit.unwrap_or('\u{FFFD}'))
        .collect()
}

fn parse_text(text: &str) -> Option<FomodConfig> {
    let mut builder = Builder::default();
    let mut tokenizer = Tokenizer::new(text);
    while let Some(token) = tokenizer.next_token() {
        match token {
            Token::Open { name, attrs, empty } => builder.open(&name, &attrs, empty),
            Token::Close { name } => builder.close(&name),
            Token::Text(value) => builder.text(value),
        }
    }
    builder.finish()
}

#[derive(Default)]
struct Builder {
    module_name: String,
    required_files: Vec<FomodFileMapping>,
    in_required_files: bool,
    steps: Vec<FomodStep>,
    step: Option<FomodStep>,
    group: Option<FomodGroup>,
    plugin: Option<FomodPlugin>,
    capture: Option<Capture>,
    text: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Capture {
    ModuleName,
    Description,
}

impl Builder {
    fn open(&mut self, name: &str, attrs: &[(String, String)], empty: bool) {
        match name {
            "modulename" => self.start_capture(Capture::ModuleName, empty),
            "requiredinstallfiles" => self.in_required_files = true,
            "installstep" => {
                if let Some(step) = self.step.take() {
                    self.steps.push(step);
                }
                self.step = Some(FomodStep {
                    name: attr(attrs, "name"),
                    groups: Vec::new(),
                });
            }
            "group" => {
                if let Some(group) = self.group.take() {
                    self.push_group(group);
                }
                let kind = attr(attrs, "type");
                self.group = Some(FomodGroup {
                    name: attr(attrs, "name"),
                    kind: if kind.is_empty() { "SelectAny".to_string() } else { kind },
                    plugins: Vec::new(),
                });
            }
            "plugin" => {
                if let Some(plugin) = self.plugin.take() {
                    self.push_plugin(plugin);
                }
                self.plugin = Some(FomodPlugin {
                    id: String::new(),
                    name: attr(attrs, "name"),
                    description: String::new(),
                    image: None,
                    files: Vec::new(),
                    selected: false,
                    locked: false,
                });
            }
            "description" => self.start_capture(Capture::Description, empty),
            "image" => {
                let path = attr(attrs, "path");
                if let (Some(plugin), false) = (self.plugin.as_mut(), path.is_empty()) {
                    plugin.image = Some(path);
                }
            }
            "file" | "folder" => {
                let source = attr(attrs, "source");
                if source.is_empty() {
                    return;
                }
                let mapping = FomodFileMapping {
                    source,
                    destination: attr(attrs, "destination"),
                    is_folder: name == "folder",
                };
                if self.in_required_files {
                    self.required_files.push(mapping);
                } else if let Some(plugin) = self.plugin.as_mut() {
                    plugin.files.push(mapping);
                }
            }
            "type" => {
                let kind = attr(attrs, "name").to_ascii_lowercase();
                if let Some(plugin) = self.plugin.as_mut() {
                    match kind.as_str() {
                        "required" => {
                            plugin.selected = true;
                            plugin.locked = true;
                        }
                        "recommended" => plugin.selected = true,
                        "notusable" => {
                            plugin.selected = false;
                            plugin.locked = true;
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn close(&mut self, name: &str) {
        match name {
            "modulename" => self.flush_capture(Capture::ModuleName),
            "description" => self.flush_capture(Capture::Description),
            "requiredinstallfiles" => self.in_required_files = false,
            "plugin" => {
                if let Some(plugin) = self.plugin.take() {
                    self.push_plugin(plugin);
                }
            }
            "group" => {
                if let Some(group) = self.group.take() {
                    self.push_group(group);
                }
            }
            "installstep" => {
                if let Some(group) = self.group.take() {
                    self.push_group(group);
                }
                if let Some(step) = self.step.take() {
                    self.steps.push(step);
                }
            }
            _ => {}
        }
    }

    fn text(&mut self, value: &str) {
        if self.capture.is_some() {
            self.text.push_str(value);
        }
    }

    fn start_capture(&mut self, capture: Capture, empty: bool) {
        if empty {
            return;
        }
        self.flush_capture(capture);
        self.capture = Some(capture);
        self.text.clear();
    }

    fn flush_capture(&mut self, capture: Capture) {
        if self.capture != Some(capture) {
            return;
        }
        let value = decode_entities(self.text.trim());
        match capture {
            Capture::ModuleName => {
                if !value.is_empty() {
                    self.module_name = value;
                }
            }
            Capture::Description => {
                if let Some(plugin) = self.plugin.as_mut() {
                    plugin.description = value;
                }
            }
        }
        self.capture = None;
        self.text.clear();
    }

    fn push_plugin(&mut self, plugin: FomodPlugin) {
        if self.group.is_none() {
            self.group = Some(FomodGroup {
                name: String::new(),
                kind: "SelectAny".to_string(),
                plugins: Vec::new(),
            });
        }
        if let Some(group) = self.group.as_mut() {
            group.plugins.push(plugin);
        }
    }

    fn push_group(&mut self, group: FomodGroup) {
        if self.step.is_none() {
            self.step = Some(FomodStep {
                name: String::new(),
                groups: Vec::new(),
            });
        }
        if let Some(step) = self.step.as_mut() {
            step.groups.push(apply_group_defaults(group));
        }
    }

    fn finish(mut self) -> Option<FomodConfig> {
        if let Some(plugin) = self.plugin.take() {
            self.push_plugin(plugin);
        }
        if let Some(group) = self.group.take() {
            self.push_group(group);
        }
        if let Some(step) = self.step.take() {
            self.steps.push(step);
        }
        if self.steps.is_empty() {
            return None;
        }
        let mut config = FomodConfig {
            module_name: if self.module_name.is_empty() {
                "FOMOD".to_string()
            } else {
                self.module_name
            },
            required_files: self.required_files,
            steps: self.steps,
        };
        for (step_index, step) in config.steps.iter_mut().enumerate() {
            for (group_index, group) in step.groups.iter_mut().enumerate() {
                for (plugin_index, plugin) in group.plugins.iter_mut().enumerate() {
                    plugin.id = format!("s{step_index}g{group_index}p{plugin_index}");
                }
            }
        }
        Some(config)
    }
}

/// Applies the group level rules so the frontend starts from the same
/// selection MO2 would show.
fn apply_group_defaults(mut group: FomodGroup) -> FomodGroup {
    let kind = group.kind.to_ascii_lowercase();
    match kind.as_str() {
        "selectall" => {
            for plugin in group.plugins.iter_mut() {
                if !plugin.locked {
                    plugin.selected = true;
                }
            }
        }
        "selectexactlyone" => {
            let chosen = group
                .plugins
                .iter()
                .position(|plugin| plugin.selected)
                .or_else(|| group.plugins.iter().position(|plugin| !plugin.locked));
            for (index, plugin) in group.plugins.iter_mut().enumerate() {
                if !plugin.locked {
                    plugin.selected = Some(index) == chosen;
                }
            }
        }
        _ => {}
    }
    group
}

fn attr(attrs: &[(String, String)], name: &str) -> String {
    attrs
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.clone())
        .unwrap_or_default()
}

enum Token<'a> {
    Open {
        name: String,
        attrs: Vec<(String, String)>,
        empty: bool,
    },
    Close {
        name: String,
    },
    Text(&'a str),
}

struct Tokenizer<'a> {
    rest: &'a str,
}

impl<'a> Tokenizer<'a> {
    fn new(text: &'a str) -> Self {
        Self { rest: text }
    }

    fn next_token(&mut self) -> Option<Token<'a>> {
        loop {
            if self.rest.is_empty() {
                return None;
            }
            let Some(lt) = self.rest.find('<') else {
                let text = self.rest;
                self.rest = "";
                return Some(Token::Text(text));
            };
            if lt > 0 {
                let text = &self.rest[..lt];
                self.rest = &self.rest[lt..];
                if text.trim().is_empty() {
                    continue;
                }
                return Some(Token::Text(text));
            }
            let after = &self.rest[1..];
            if after.starts_with("!--") {
                let end = after.find("-->").map(|index| index + 3).unwrap_or(after.len());
                self.rest = &after[end..];
                continue;
            }
            if after.starts_with('?') || after.starts_with('!') {
                let end = after.find('>').map(|index| index + 1).unwrap_or(after.len());
                self.rest = &after[end..];
                continue;
            }
            let Some(gt) = after.find('>') else {
                self.rest = "";
                return None;
            };
            let inner = after[..gt].trim();
            self.rest = &after[gt + 1..];
            if let Some(name) = inner.strip_prefix('/') {
                return Some(Token::Close {
                    name: name.trim().to_ascii_lowercase(),
                });
            }
            let empty = inner.ends_with('/');
            let body = if empty {
                inner[..inner.len() - 1].trim_end()
            } else {
                inner
            };
            let mut parts = body.splitn(2, char::is_whitespace);
            let name = parts.next().unwrap_or("").to_ascii_lowercase();
            return Some(Token::Open {
                name,
                attrs: parse_attrs(parts.next().unwrap_or("")),
                empty,
            });
        }
    }
}

fn parse_attrs(input: &str) -> Vec<(String, String)> {
    let chars: Vec<char> = input.chars().collect();
    let mut attrs = Vec::new();
    let mut index = 0usize;
    while index < chars.len() {
        while index < chars.len() && (chars[index].is_whitespace() || chars[index] == ',') {
            index += 1;
        }
        let key_start = index;
        while index < chars.len() && !chars[index].is_whitespace() && chars[index] != '=' {
            index += 1;
        }
        if index == key_start {
            index += 1;
            continue;
        }
        let key: String = chars[key_start..index]
            .iter()
            .copied()
            .collect::<String>()
            .to_ascii_lowercase();
        while index < chars.len() && chars[index].is_whitespace() {
            index += 1;
        }
        if index >= chars.len() || chars[index] != '=' {
            continue;
        }
        index += 1;
        while index < chars.len() && chars[index].is_whitespace() {
            index += 1;
        }
        if index >= chars.len() {
            break;
        }
        let value = if chars[index] == '"' || chars[index] == '\'' {
            let quote = chars[index];
            index += 1;
            let value_start = index;
            while index < chars.len() && chars[index] != quote {
                index += 1;
            }
            let value: String = chars[value_start..index].iter().copied().collect();
            index += 1;
            value
        } else {
            let value_start = index;
            while index < chars.len() && !chars[index].is_whitespace() {
                index += 1;
            }
            chars[value_start..index].iter().copied().collect()
        };
        attrs.push((key, decode_entities(value.trim())));
    }
    attrs
}

/// Decodes the XML entities FOMOD descriptions use for line breaks and quotes.
fn decode_entities(value: &str) -> String {
    if !value.contains('&') {
        return value.to_string();
    }
    let mut output = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(index) = rest.find('&') {
        output.push_str(&rest[..index]);
        let tail = &rest[index..];
        let Some(end) = tail.find(';') else {
            output.push_str(tail);
            return output;
        };
        let entity = &tail[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => entity
                .strip_prefix('#')
                .and_then(|digits| {
                    if let Some(hex) = digits.strip_prefix(['x', 'X']) {
                        u32::from_str_radix(hex, 16).ok()
                    } else {
                        digits.parse::<u32>().ok()
                    }
                })
                .and_then(char::from_u32),
        };
        match decoded {
            Some(character) => output.push(character),
            None => output.push_str(&tail[..=end]),
        }
        rest = &tail[end + 1..];
    }
    output.push_str(rest);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<config xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
  <moduleName>神话天际 9.4.0</moduleName>
  <installSteps order="Explicit">
    <installStep name="说明">
      <optionalFileGroups order="Explicit">
        <group name="用户必读" type="SelectAll">
          <plugins order="Explicit">
            <plugin name="我已阅读">
              <description>第一行&#13;&#10;第二行</description>
              <files>
                <folder source="0-官方必装包" destination="" priority="0" />
                <file source="readme.txt" destination="docs/readme.txt" priority="0" />
              </files>
              <typeDescriptor><type name="Optional"/></typeDescriptor>
            </plugin>
          </plugins>
        </group>
      </optionalFileGroups>
    </installStep>
    <installStep name="汉化与字体">
      <optionalFileGroups>
        <group name="汉化包" type="SelectExactlyOne">
          <plugins>
            <plugin name="ANK 汉化">
              <files><folder source="1-汉化" destination="" priority="0" /></files>
              <typeDescriptor><type name="Recommended"/></typeDescriptor>
            </plugin>
            <plugin name="其它汉化">
              <files><folder source="1-其它" destination="" priority="0" /></files>
            </plugin>
          </plugins>
        </group>
      </optionalFileGroups>
    </installStep>
  </installSteps>
</config>"#;

    #[test]
    fn reads_steps_groups_and_file_mappings() {
        let config = parse(SAMPLE.as_bytes()).unwrap();
        assert_eq!(config.module_name, "神话天际 9.4.0");
        assert_eq!(config.steps.len(), 2);
        assert_eq!(config.steps[0].name, "说明");
        let group = &config.steps[0].groups[0];
        assert_eq!(group.kind, "SelectAll");
        let plugin = &group.plugins[0];
        assert_eq!(plugin.description, "第一行\r\n第二行");
        assert_eq!(plugin.files.len(), 2);
        assert!(plugin.files[0].is_folder);
        assert_eq!(plugin.files[0].source, "0-官方必装包");
        assert_eq!(plugin.files[1].destination, "docs/readme.txt");
        // SelectAll turns every optional entry on by default.
        assert!(plugin.selected);
        assert!(!plugin.locked);
    }

    #[test]
    fn select_exactly_one_starts_with_the_recommended_entry() {
        let config = parse(SAMPLE.as_bytes()).unwrap();
        let group = &config.steps[1].groups[0];
        assert_eq!(group.plugins.len(), 2);
        assert!(group.plugins[0].selected);
        assert!(!group.plugins[1].selected);
    }

    #[test]
    fn rejects_payloads_without_steps() {
        assert!(parse(b"<config><moduleName>x</moduleName></config>").is_none());
        assert!(parse(b"").is_none());
    }

    #[test]
    fn reads_utf16_module_config_written_by_fomods_creation_tool() {
        let mut bytes = vec![0xFF, 0xFE];
        for unit in SAMPLE.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let config = parse(&bytes).expect("UTF-16LE config must parse");
        assert_eq!(config.module_name, "神话天际 9.4.0");
        assert_eq!(config.steps.len(), 2);
        assert_eq!(config.steps[1].groups[0].plugins.len(), 2);
        assert!(config.steps[1].groups[0].plugins[0].selected);
    }

    #[test]
    fn reads_bomless_utf16be_module_config() {
        let mut bytes = Vec::new();
        for unit in SAMPLE.encode_utf16() {
            bytes.extend_from_slice(&unit.to_be_bytes());
        }
        let config = parse(&bytes).expect("UTF-16BE config must parse");
        assert_eq!(config.steps.len(), 2);
    }

    #[test]
    fn reads_required_install_files_outside_the_optional_groups() {
        let xml = r#"<config>
  <moduleName>Required Pack</moduleName>
  <requiredInstallFiles>
    <folder source="0-SMP物理前置AIO" destination="" />
    <file source="note.txt" destination="docs/note.txt" />
  </requiredInstallFiles>
  <installSteps><installStep name="Step"><optionalFileGroups>
    <group name="Group" type="SelectAny"><plugins>
      <plugin name="Optional"><files><folder source="Option" destination="" /></files></plugin>
    </plugins></group>
  </optionalFileGroups></installStep></installSteps>
</config>"#;
        let config = parse(xml.as_bytes()).unwrap();
        assert_eq!(config.required_files.len(), 2);
        assert!(config.required_files[0].is_folder);
        assert_eq!(config.required_files[0].source, "0-SMP物理前置AIO");
        assert_eq!(config.required_files[1].destination, "docs/note.txt");
        assert!(!config.required_files[1].is_folder);
        // Required entries must not leak into the neighbouring optional plugin.
        assert_eq!(config.steps[0].groups[0].plugins[0].files.len(), 1);
    }

    #[test]
    fn parses_real_down_pack_required_install_files_when_requested() {
        let Ok(path) = std::env::var("HSL_TEST_DOWN_ZIP") else {
            return;
        };
        use std::io::Read as _;
        let file = std::fs::File::open(path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let index = (0..archive.len())
            .find(|index| {
                archive
                    .by_index(*index)
                    .ok()
                    .and_then(|entry| {
                        entry
                            .name()
                            .ok()
                            .map(|name| name.to_ascii_lowercase().ends_with("fomod/moduleconfig.xml"))
                    })
                    .unwrap_or(false)
            })
            .expect("ModuleConfig.xml entry");
        let mut bytes = Vec::new();
        archive.by_index(index).unwrap().read_to_end(&mut bytes).unwrap();
        let config = parse(&bytes).expect("real 下篇 ModuleConfig.xml must parse");
        assert_eq!(config.required_files.len(), 7);
        assert!(config
            .required_files
            .iter()
            .any(|mapping| mapping.source == "0-SMP物理前置AIO" && mapping.is_folder));
    }

}
