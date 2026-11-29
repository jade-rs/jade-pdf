//! docx-rsのrunをまとめ、編集可能なw:rubyとして梱包する。
use super::{ConvertError, inline_ruby::MARKER};
use docx_rs::XMLDocx;
use quick_xml::{Reader, events::Event};
use std::{io::Write, ops::Range};

/// 生成時の読みと親文字の位置・サイズを表すOOXML属性。
struct Properties {
    /// 読みと親文字の原本の寄せ。
    align: &'static str,
    /// 読みの半ポイントのフォントサイズ。
    size: usize,
    /// 親文字から読みの基線までの半ポイントの距離。
    raise: usize,
    /// 親文字の半ポイントのフォントサイズ。
    base_size: usize,
    /// 読みの言語。
    language: &'static str,
}

impl Properties {
    /// 自前で生成したstyleの値だけをWordの有限な属性へ戻す。
    fn parse(value: &[u8]) -> Result<Self, ConvertError> {
        let value = std::str::from_utf8(value).map_err(error)?;
        let words = value.split('_').collect::<Vec<_>>();
        let [align, size, raise, base_size, language] = words.as_slice() else {
            return Err(error("invalid guide properties"));
        };
        let align = match *align {
            "left" => "left",
            "center" => "center",
            "right" => "right",
            _ => return Err(error("invalid alignment")),
        };
        let language = match *language {
            "ja-JP" => "ja-JP",
            "en-US" => "en-US",
            _ => return Err(error("invalid language")),
        };
        Ok(Self {
            align,
            size: size.parse().map_err(error)?,
            raise: raise.parse().map_err(error)?,
            base_size: base_size.parse().map_err(error)?,
            language,
        })
    }
}

/// 本文と各header/footerに組み込まれた親文字と読みを変換する。
pub(super) fn apply(package: &mut XMLDocx) -> Result<(), ConvertError> {
    for part in std::iter::once(&mut package.document)
        .chain(package.headers.iter_mut())
        .chain(package.footers.iter_mut())
    {
        replace(part)?;
    }
    Ok(())
}

/// 元のrun書式とエスケープ済み文字はそのままに、自前の読みstyleだけを置換する。
fn replace(part: &mut Vec<u8>) -> Result<(), ConvertError> {
    if !part
        .windows(MARKER.len())
        .any(|bytes| bytes == MARKER.as_bytes())
    {
        return Ok(());
    }
    let mut reader = Reader::from_reader(part.as_slice());
    let mut runs = Vec::<(usize, Option<(Range<usize>, Properties)>)>::new();
    let mut previous = None::<Range<usize>>;
    let mut output = Vec::new();
    let mut copied = 0;
    loop {
        let start = reader.buffer_position() as usize;
        let event = reader.read_event().map_err(error)?;
        let end = reader.buffer_position() as usize;
        match event {
            Event::Start(ref element) if element.name().as_ref() == b"w:r" => {
                runs.push((start, None));
            }
            Event::Empty(ref element) if element.name().as_ref() == b"w:rStyle" => {
                let Some(attribute) = element.try_get_attribute(b"w:val").map_err(error)? else {
                    continue;
                };
                let Some(value) = attribute.value.strip_prefix(MARKER.as_bytes()) else {
                    continue;
                };
                let (_, marker) = runs.last_mut().ok_or_else(|| error("guide outside run"))?;
                if marker.is_some() {
                    return Err(error("run has multiple guide styles"));
                }
                *marker = Some((start..end, Properties::parse(value)?));
            }
            Event::End(ref element) if element.name().as_ref() == b"w:r" => {
                let (run_start, marker) = runs.pop().ok_or_else(|| error("unpaired run"))?;
                let Some((marker, properties)) = marker else {
                    previous = Some(run_start..end);
                    continue;
                };
                let base = previous
                    .take()
                    .filter(|base| {
                        base.start >= copied
                            && base.end <= run_start
                            && part[base.end..run_start]
                                .iter()
                                .all(u8::is_ascii_whitespace)
                    })
                    .ok_or_else(|| error("missing adjacent base run"))?;
                if copied == 0 {
                    output.reserve(part.len());
                }
                output.extend_from_slice(&part[copied..base.start]);
                write!(
                    output,
                    concat!(
                        "<w:r><w:ruby><w:rubyPr><w:rubyAlign w:val=\"{}\"/>",
                        "<w:hps w:val=\"{}\"/><w:hpsRaise w:val=\"{}\"/>",
                        "<w:hpsBaseText w:val=\"{}\"/><w:lid w:val=\"{}\"/></w:rubyPr><w:rt>"
                    ),
                    properties.align,
                    properties.size,
                    properties.raise,
                    properties.base_size,
                    properties.language
                )
                .map_err(error)?;
                output.extend_from_slice(&part[run_start..marker.start]);
                output.extend_from_slice(&part[marker.end..end]);
                output.extend_from_slice(b"</w:rt><w:rubyBase>");
                output.extend_from_slice(&part[base]);
                output.extend_from_slice(b"</w:rubyBase></w:ruby></w:r>");
                copied = end;
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if copied > 0 {
        output.extend_from_slice(&part[copied..]);
        *part = output;
    }
    Ok(())
}

/// 生成XMLの不整合を公開前の梱包エラーに変換する。
fn error(message: impl std::fmt::Display) -> ConvertError {
    ConvertError::Pack(format!("ruby: {message}"))
}
