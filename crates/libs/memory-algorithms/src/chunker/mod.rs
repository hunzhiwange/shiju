//! Markdown 分块：依次按标题、段落和行拆分超限内容。
//!
//! # 示例
//!
//! ```ignore
//! use memory_algorithms::chunker::chunk_markdown;
//!
//! let markdown = r#"
//! # 第一章
//!
//! 这是第一段内容。
//!
//! # 第二章
//!
//! 这是第二段内容。
//! "#;
//!
//! let chunks = chunk_markdown(markdown, 100);
//! for chunk in chunks {
//!     println!("Chunk {}: {:?}", chunk.index, chunk.heading);
//! }
//! ```

use std::rc::Rc;

/// 文档分块，保留所属标题及从零开始的连续索引。
#[derive(Debug, Clone)]
pub struct Chunk {
    /// 分块在序列中的位置索引
    pub index: usize,
    /// 分块的文本内容
    pub content: String,
    /// 分块所属的标题（如果有），使用 Rc 以支持多个分块共享同一标题
    pub heading: Option<Rc<str>>,
}

/// 按标题、段落、行的优先级分块，使用 `max_tokens * 4` 估算字节预算。
///
/// 返回的内容去除首尾空白，空输入返回空向量。标题通过 `heading` 关联；
/// 单行过长时仍完整保留，因此预算不是严格上限。
pub fn chunk_markdown(text: &str, max_tokens: usize) -> Vec<Chunk> {
    if text.trim().is_empty() {
        return Vec::new();
    }

    // 以每 token 约 4 字节估算预算。
    let max_chars = max_tokens * 4;
    let sections = split_on_headings(text);
    let mut chunks = Vec::with_capacity(sections.len());

    for (heading, body) in sections {
        let heading: Option<Rc<str>> = heading.map(Rc::from);
        let full = if let Some(ref h) = heading { format!("{h}\n{body}") } else { body.clone() };

        if full.len() <= max_chars {
            chunks.push(Chunk {
                index: chunks.len(),
                content: full.trim().to_string(),
                heading: heading.clone(),
            });
        } else {
            let paragraphs = split_on_blank_lines(&body);
            let mut current = heading.as_deref().map_or_else(String::new, |h| format!("{h}\n"));

            for para in paragraphs {
                if current.len() + para.len() > max_chars && !current.trim().is_empty() {
                    chunks.push(Chunk {
                        index: chunks.len(),
                        content: current.trim().to_string(),
                        heading: heading.clone(),
                    });
                    // 重置当前累积内容，重新加上标题
                    current = heading.as_deref().map_or_else(String::new, |h| format!("{h}\n"));
                }

                if para.len() > max_chars {
                    if !current.trim().is_empty() {
                        chunks.push(Chunk {
                            index: chunks.len(),
                            content: current.trim().to_string(),
                            heading: heading.clone(),
                        });
                        current = heading.as_deref().map_or_else(String::new, |h| format!("{h}\n"));
                    }
                    for line_chunk in split_on_lines(&para, max_chars) {
                        chunks.push(Chunk {
                            index: chunks.len(),
                            content: line_chunk.trim().to_string(),
                            heading: heading.clone(),
                        });
                    }
                } else {
                    current.push_str(&para);
                    current.push('\n');
                }
            }

            if !current.trim().is_empty() {
                chunks.push(Chunk {
                    index: chunks.len(),
                    content: current.trim().to_string(),
                    heading: heading.clone(),
                });
            }
        }
    }

    chunks.retain(|c| !c.content.is_empty());

    for (i, chunk) in chunks.iter_mut().enumerate() {
        chunk.index = i;
    }

    chunks
}

/// 仅识别行首的 `# `、`## `、`### `；返回标题与不含标题的正文。
/// 标题前的正文没有所属标题。
fn split_on_headings(text: &str) -> Vec<(Option<String>, String)> {
    let mut sections = Vec::new();
    let mut current_heading: Option<String> = None;
    let mut current_body = String::new();

    for line in text.lines() {
        if line.starts_with("# ") || line.starts_with("## ") || line.starts_with("### ") {
            if !current_body.trim().is_empty() || current_heading.is_some() {
                sections.push((current_heading.take(), std::mem::take(&mut current_body)));
            }
            current_heading = Some(line.to_string());
        } else {
            current_body.push_str(line);
            current_body.push('\n');
        }
    }

    if !current_body.trim().is_empty() || current_heading.is_some() {
        sections.push((current_heading, current_body));
    }

    sections
}

/// 按仅含空白的行分段，连续空行合并为一个分隔点，保留段落内换行。
fn split_on_blank_lines(text: &str) -> Vec<String> {
    let mut paragraphs = Vec::new();
    let mut current = String::new();

    for line in text.lines() {
        if line.trim().is_empty() {
            if !current.trim().is_empty() {
                paragraphs.push(std::mem::take(&mut current));
            }
        } else {
            current.push_str(line);
            current.push('\n');
        }
    }

    if !current.trim().is_empty() {
        paragraphs.push(current);
    }

    paragraphs
}

/// 按行累积到字节预算，保留换行；超限单行仍完整返回。
/// 零预算时也保留各行，容量估算使用最小除数 1。
fn split_on_lines(text: &str, max_chars: usize) -> Vec<String> {
    let mut chunks = Vec::with_capacity(text.len() / max_chars.max(1) + 1);
    let mut current = String::new();

    for line in text.lines() {
        if current.len() + line.len() + 1 > max_chars && !current.is_empty() {
            chunks.push(std::mem::take(&mut current));
        }
        // 将当前行添加到累积内容（注意：即使超过限制也会添加，保证不丢失内容）
        current.push_str(line);
        current.push('\n');
    }

    if !current.is_empty() {
        chunks.push(current);
    }

    chunks
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
