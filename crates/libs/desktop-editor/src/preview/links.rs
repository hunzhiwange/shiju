use std::path::Path;

/// 按当前文档目录解析链接，保留标签原有的绝对路径或检出目录相对路径。
pub fn resolve_document_path(source: &str, project: Option<&str>, link: &str) -> Option<String> {
    // 网关与桌面端的路径分隔符可能不同，不能依赖客户端文件系统。
    let source = source.replace('\\', "/");
    let parent = Path::new(&source).parent()?;
    let root = project.map(|root| root.replace('\\', "/"));
    let boundary = if parent.has_root() || source.as_bytes().get(1) == Some(&b':') {
        root.as_deref().map(Path::new).filter(|root| parent.starts_with(root)).unwrap_or(parent)
    } else {
        Path::new("")
    };
    resolve(parent, boundary, link)
}

pub fn resolve_project_path(root: &str, link: &str) -> Option<String> {
    let root = root.replace('\\', "/");
    let root = Path::new(&root);
    if root.as_os_str().is_empty() {
        return None;
    }
    resolve(root, root, link)
}

fn resolve(parent: &Path, boundary: &Path, link: &str) -> Option<String> {
    let link = link.replace('\\', "/");
    if link.starts_with('/')
        || link.contains(':')
        || matches!(link.rsplit('/').next()?, "" | "." | "..")
    {
        return None;
    }
    let mut directory = parent.to_owned();
    for part in link.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if directory == boundary || !directory.pop() {
                    return None;
                }
            }
            name => directory.push(name),
        }
    }
    Some(directory.to_str()?.replace('\\', "/"))
}

/// 使用编辑器自身的折行、折叠及字宽计算，读取当前缓冲区中的路径。
pub fn editor_link_at(editor: &iced_code_editor::CodeEditor, point: iced::Point) -> Option<String> {
    let position = editor.lsp_position_at_point(point)?;
    let text = editor.content();
    let line = text.lines().nth(position.line as usize)?;
    let (hit, _) = line.char_indices().nth(position.character as usize)?;
    let plain = matches!(
        editor.syntax(),
        "plaintext" | "txt" | "log" | "yaml" | "yml" | "toml" | "ini" | "md" | "markdown"
    );
    path_at(line, hit, plain).map(str::to_owned)
}

fn path_at(line: &str, hit: usize, plain: bool) -> Option<&str> {
    for quote in ['"', '\'', '`'] {
        let mut marks = line.match_indices(quote);
        while let (Some((left, _)), Some((right, _))) = (marks.next(), marks.next()) {
            if (left + 1..right).contains(&hit) {
                let value = &line[left + 1..right];
                return is_reference(value, true).then_some(value);
            }
        }
    }
    let separator = |ch: char| ch.is_whitespace() || "<>=\"'`|()[]{},;，。；：！？、".contains(ch);
    let start = line[..hit]
        .rfind(separator)
        .map_or(0, |i| i + line[i..].chars().next().unwrap().len_utf8());
    let end = line[hit..].find(separator).map_or(line.len(), |i| hit + i);
    let value = line[start..end].trim_end_matches(['.', '!', '?']);
    (hit < start + value.len() && is_reference(value, plain)).then_some(value)
}

fn is_reference(value: &str, allow_filename: bool) -> bool {
    let (path, _) = split_location(value);
    if path.starts_with(['/', '\\', '~']) || path.contains(':') || path.contains(char::is_control) {
        return false;
    }
    // 普通代码中的对象成员和除法表达式继续交给语言服务器。
    path.starts_with("./")
        || path.starts_with("../")
        || ((allow_filename || path.contains(['/', '\\']))
            && Path::new(path).extension().and_then(|ext| ext.to_str()).is_some_and(|ext| {
                ext.starts_with(char::is_alphabetic) && ext.chars().all(char::is_alphanumeric)
            }))
}

/// 返回从 1 开始的行列，支持文件链接和编译器诊断中的常见写法。
pub fn split_location(value: &str) -> (&str, Option<(usize, usize)>) {
    let number = |s: &str| s.parse::<usize>().ok().filter(|&n| n > 0);
    let (target, fragment) = value.split_once('#').unwrap_or((value, ""));
    let path = target.split_once('?').map_or(target, |(path, _)| path);
    if let Some(line) = fragment.strip_prefix('L').or_else(|| fragment.strip_prefix("line-"))
        && let Some(line) = number(line.split("-L").next().unwrap_or_default())
    {
        return (path, Some((line, 1)));
    }
    if let Some((base, last)) = path.rsplit_once(':')
        && base.contains(['.', '/', '\\'])
        && let Some(last) = number(last)
    {
        if let Some((file, line)) = base.rsplit_once(':')
            && let Some(line) = number(line)
        {
            return (file, Some((line, last)));
        }
        return (base, Some((last, 1)));
    }
    (path, None)
}

#[cfg(test)]
#[path = "links_tests.rs"]
mod tests;
