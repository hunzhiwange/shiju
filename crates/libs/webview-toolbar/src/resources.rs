//! 工具栏 HTML、脚本与共享图标引用。

const ARROW_LEFT_ICON: &str = include_str!("../../../../assets/icons/bootstrap/arrow-left.svg");
const ARROW_RIGHT_ICON: &str = include_str!("../../../../assets/icons/bootstrap/arrow-right.svg");
const RELOAD_ICON: &str = include_str!("../../../../assets/icons/bootstrap/arrow-clockwise.svg");
const GLOBE_ICON: &str = include_str!("../../../../assets/icons/bootstrap/globe.svg");
const CLOSE_ICON: &str = include_str!("../../../../assets/icons/bootstrap/x-lg.svg");
const DOWNLOAD_ICON: &str = include_str!("../../../../assets/icons/bootstrap/download.svg");

const TOOLBAR_TEMPLATE: &str = r#"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>
  :root {
    color-scheme: dark;
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
  }
  * {
    box-sizing: border-box;
  }
  html, body {
    width: 100%;
    height: 100%;
    margin: 0;
    overflow: hidden;
    background: #10172a;
  }
  body {
    padding: 0;
  }
  .toolbar {
    display: flex;
    align-items: center;
    width: 100%;
    height: 100%;
    padding: 4px 6px;
    gap: 5px;
    border: 1px solid #26365f;
    border-radius: 0;
    background: #182341;
  }
  button {
    display: inline-flex;
    flex: 0 0 auto;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    margin: 0;
    padding: 6px;
    border: 0;
    border-radius: 6px;
    color: rgba(240, 244, 255, 0.88);
    background: transparent;
    cursor: pointer;
  }
  button:hover {
    background: rgba(72, 88, 124, 0.62);
  }
  button:active {
    background: rgba(82, 101, 142, 0.72);
  }
  button svg {
    width: 16px;
    height: 16px;
    pointer-events: none;
  }
  #download-result {
    color: #edf2ff;
    font-size: 12px;
    white-space: nowrap;
  }
  [data-action="downloads"][data-unread], [data-action="downloads"][aria-pressed="true"] {
    background: #324881;
  }
  #address {
    min-width: 0;
    height: 28px;
    flex: 1 1 auto;
    padding: 5px 10px;
    border: 1px solid #304575;
    border-radius: 12px;
    outline: none;
    color: #edf2ff;
    caret-color: #edf2ff;
    background: #202d53;
    font: 12px -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
  }
  #address::placeholder {
    color: rgba(237, 242, 255, 0.42);
  }
  #address:focus {
    border-color: rgba(89, 131, 230, 0.82);
  }
</style>
</head>
<body>
  <div class="toolbar">
    <button type="button" data-action="back" title="后退">__ARROW_LEFT__</button>
    <button type="button" data-action="forward" title="前进">__ARROW_RIGHT__</button>
    <input id="address" data-action="navigate" type="text" placeholder="输入网址"
           autocomplete="off" autocapitalize="off" spellcheck="false">
    <button type="button" data-action="reload" title="刷新">__RELOAD__</button>
    <button type="button" data-action="open_external" title="在外部浏览器中打开">__GLOBE__</button>
    <span id="download-result" role="status" hidden></span>
    <button type="button" data-action="downloads" title="下载记录" aria-label="下载记录" aria-pressed="false">__DOWNLOAD__</button>
    <button type="button" data-action="close" title="关闭">__CLOSE__</button>
  </div>
<script>
  const address = document.getElementById('address');
  const downloadButton = document.querySelector('[data-action="downloads"]');
  const downloadResult = document.getElementById('download-result');
  let downloadTimer;

  function post(type, url) {
    if (!window.ipc || typeof window.ipc.postMessage !== 'function') {
      return;
    }
    const message = url === undefined ? { type } : { type, url };
    window.ipc.postMessage(JSON.stringify(message));
  }

  document.querySelectorAll('button[data-action]').forEach((button) => {
    button.addEventListener('click', () => {
      const action = button.dataset.action;
      if (action === 'downloads') delete downloadButton.dataset.unread;
      if (action === 'open_external') {
        post(action, address.value);
      } else {
        post(action);
      }
    });
  });

  address.addEventListener('keydown', (event) => {
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'a') {
      event.preventDefault();
      address.select();
      return;
    }
    if (event.key === 'Enter') {
      post('navigate', address.value);
      address.blur();
    }
  });

  window.VibeWindowToolbar = {
    setAddress(value) {
      address.value = String(value || '');
    },
    selectDownloads(selected) {
      downloadButton.setAttribute('aria-pressed', String(selected));
      if (selected) delete downloadButton.dataset.unread;
    },
    reportDownload(label) {
      downloadButton.dataset.unread = '';
      downloadResult.textContent = label;
      downloadResult.hidden = false;
      clearTimeout(downloadTimer);
      downloadTimer = setTimeout(() => { downloadResult.hidden = true; }, 4500);
    }
  };
</script>
</body>
</html>
"#;

pub fn toolbar_html() -> String {
    toolbar_html_with_locale(config_ui::DesktopLocale::default())
}

pub fn toolbar_html_with_locale(locale: config_ui::DesktopLocale) -> String {
    let i18n = desktop_i18n::I18n::new(locale);
    let language = match locale {
        config_ui::DesktopLocale::SimplifiedChinese => "zh-CN",
        config_ui::DesktopLocale::TraditionalChinese => "zh-TW",
        config_ui::DesktopLocale::English => "en",
    };
    TOOLBAR_TEMPLATE
        .replace("lang=\"zh-CN\"", &format!("lang=\"{language}\""))
        .replace("后退", i18n.__("后退"))
        .replace("前进", i18n.__("前进"))
        .replace("输入网址", i18n.__("输入网址"))
        .replace("刷新", i18n.__("刷新"))
        .replace("在外部浏览器中打开", i18n.__("在外部浏览器中打开"))
        .replace("下载记录", i18n.__("下载记录"))
        .replace("关闭", i18n.__("关闭"))
        .replace("__ARROW_LEFT__", ARROW_LEFT_ICON)
        .replace("__ARROW_RIGHT__", ARROW_RIGHT_ICON)
        .replace("__RELOAD__", RELOAD_ICON)
        .replace("__GLOBE__", GLOBE_ICON)
        .replace("__DOWNLOAD__", DOWNLOAD_ICON)
        .replace("__CLOSE__", CLOSE_ICON)
}

pub fn toolbar_address_script(address: &str) -> Result<String, serde_json::Error> {
    let address = serde_json::to_string(address)?;
    Ok(format!("window.VibeWindowToolbar?.setAddress({address});"))
}

/// Refresh visible controls without reloading the page or replacing the address.
pub fn toolbar_locale_script(
    locale: config_ui::DesktopLocale,
) -> Result<String, serde_json::Error> {
    let i18n = desktop_i18n::I18n::new(locale);
    let language = match locale {
        config_ui::DesktopLocale::SimplifiedChinese => "zh-CN",
        config_ui::DesktopLocale::TraditionalChinese => "zh-TW",
        config_ui::DesktopLocale::English => "en",
    };
    let labels = serde_json::to_string(&[
        ("back", i18n.__("后退")),
        ("forward", i18n.__("前进")),
        ("reload", i18n.__("刷新")),
        ("open_external", i18n.__("在外部浏览器中打开")),
        ("downloads", i18n.__("下载记录")),
        ("close", i18n.__("关闭")),
    ])?;
    let placeholder = serde_json::to_string(i18n.__("输入网址"))?;
    Ok(format!(
        r#"document.documentElement.lang='{language}';
for (const [action,label] of {labels}) {{
 const element=document.querySelector('[data-action="'+action+'"]');
 if(element) {{element.title=label;element.setAttribute('aria-label',label);}}
}}
const input=document.querySelector('input');if(input) input.placeholder={placeholder};"#
    ))
}

pub fn toolbar_download_script(label: &str) -> Result<String, serde_json::Error> {
    Ok(format!("window.VibeWindowToolbar?.reportDownload({});", serde_json::to_string(label)?))
}
