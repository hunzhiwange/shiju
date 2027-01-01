use super::*;

fn property_value(property: &Property, i18n: I18n) -> Option<PropertyValue> {
    let choice = || property.options.iter().find(|option| !option.archived).map(|v| v.id.clone());
    let sample = i18n.__("登录").to_owned();
    Some(match property.kind {
        Kind::SingleSelect => PropertyValue::SingleSelect(choice()?),
        Kind::MultiSelect => PropertyValue::MultiSelect(vec![choice()?]),
        Kind::Text => PropertyValue::Text(sample),
        Kind::TextList => PropertyValue::TextList(vec![sample]),
        Kind::Number => PropertyValue::Number("1".into()),
        Kind::Checkbox => PropertyValue::Checkbox(true),
        Kind::Date => PropertyValue::Date(Local::now().date_naive().to_string()),
        Kind::Link => PropertyValue::Link("https://example.com/".into()),
        Kind::LinkList => PropertyValue::LinkList(vec!["https://example.com/".into()]),
        // Member IDs are project-specific and cannot be inferred from an assignee name.
        Kind::Member | Kind::MultiMember => return None,
    })
}

impl Catalog<'_> {
    pub(super) fn property_example(self, i18n: I18n) -> Value {
        self.properties
            .iter()
            .filter(|p| !p.archived)
            .find_map(|p| {
                let value = property_value(p, i18n)?;
                Some(json!({(p.id.clone()): value}))
            })
            .unwrap_or_else(|| json!({}))
    }

    pub fn availability(self, i18n: I18n) -> &'static str {
        i18n.__(if self.loading {
            "正在加载项目选项…"
        } else if self.failed {
            "项目选项加载失败，请重新加载。"
        } else {
            "当前项目暂无可用选项"
        })
    }

    fn property_guide(self, i18n: I18n) -> Vec<String> {
        let mut lines = Vec::new();
        for property in self.properties.iter().filter(|p| !p.archived) {
            let kind = serde_json::to_value(property.kind).expect("property kind");
            lines.push(format!(
                "{} → {}  ({})",
                property.name,
                property.id,
                kind.as_str().unwrap_or_default()
            ));
            if property.kind.has_options() {
                lines.extend(
                    property
                        .options
                        .iter()
                        .filter(|option| !option.archived)
                        .map(|choice| format!("  {} → {}", choice.name, choice.id)),
                );
            }
            if let Some(value) = property_value(property, i18n) {
                lines.push(json!({(property.id.clone()):value}).to_string());
            } else if matches!(property.kind, Kind::Member | Kind::MultiMember) {
                lines.push(i18n.__("成员使用成员 ID，多选使用 ID 数组。").into());
            }
        }
        lines
    }

    fn field_guide(self, key: &str, i18n: I18n) -> String {
        let mut lines = Vec::new();
        match key {
            "task_type"
            | "status"
            | "resolution"
            | "archived"
            | "priority"
            | "label_ids"
            | "module_ids"
            | "affected_version_ids"
            | "release_ids" => {
                let options = self.options(key, i18n);
                match key {
                    "task_type" => {
                        lines.push(i18n.__("可填名称或英文标识，留空默认为 task。").into())
                    }
                    "status" => {
                        if let Some(workflow) = self.settings.and_then(TaskBoardSettings::workflow)
                        {
                            lines.push(
                                i18n.sprintf(
                                    "默认状态为 %s",
                                    &[workflow.initial_status_key.into()],
                                ),
                            );
                        }
                    }
                    "priority" => lines.push(i18n.sprintf(
                        "填写正整数，默认值为 %u。",
                        &[self.settings.map_or(999, |s| s.default_priority).into()],
                    )),
                    _ if key.ends_with("_ids") && !options.is_empty() => lines.push(
                        i18n.__("JSON 使用 ID 数组，表格中用 | 分隔。也可使用唯一名称。").into(),
                    ),
                    _ => {}
                }
                lines.extend(options.into_iter().map(|(name, value)| format!("{name} → {value}")));
            }
            "properties" => lines = self.property_guide(i18n),
            "title" => lines.push(i18n.__("任务名称。title 和 prompt 至少填一项。").into()),
            "prompt" => lines.push(i18n.__("任务的具体要求。留空时使用 title。").into()),
            "assignee" => {
                lines.push(i18n.__("填写负责人名称，未知时留空。工作流可指定负责人。").into())
            }
            "start_date" | "due_date" => {
                lines.push(i18n.__("格式为 YYYY-MM-DD，截止日期不能早于开始日期。").into())
            }
            "title_color" => lines.push(i18n.__("使用 #RRGGBB，例如 #2563EB。").into()),
            "scheduled_at" => {
                lines.push(i18n.__("使用带时区的 RFC 3339 未来时间。终态任务不能定时执行。").into())
            }
            _ => {}
        }
        if lines.is_empty() {
            lines.push(self.availability(i18n).into());
        }
        lines.join("\n")
    }

    pub fn help(self, key: &str, i18n: I18n) -> String {
        let mut body = self.field_guide(key, i18n);
        if key == "assignee" {
            let assignees = self.assignees();
            if !assignees.is_empty() {
                body.push_str(&format!(
                    "\n{}\n{}",
                    i18n.__("项目中已有的负责人"),
                    assignees.join("\n")
                ));
            }
        }
        body
    }
}

impl ImportState {
    // Only include explicitly selected assignees and values. Never read the import editor.
    pub fn ai_prompt(&self, catalog: Catalog<'_>, i18n: I18n) -> String {
        let mut sections = vec![i18n.__("请把我提供的内容拆成任务，只输出合法 JSON 数组。每项是一个对象，只使用下列字段，不要输出 Markdown、注释或解释。").to_owned(),
            i18n.__("每项至少填写 title 或 prompt 中已选的一项。枚举使用英文标识，关联字段使用项目 ID 数组。不要编造 ID，不确定的可选字段可省略。").to_owned()];
        for &(key, label) in IMPORT_FIELDS.iter().filter(|(key, _)| self.fields.contains(key)) {
            let mut section =
                format!("{} ({key})\n{}", i18n.__(label), catalog.field_guide(key, i18n));
            if let Some(value) = self.defaults.example_value(key, 0) {
                section.push('\n');
                let selected = self.defaults.selected(key);
                if selected.len() > 1 && !key.ends_with("_ids") {
                    let choices = (0..selected.len())
                        .filter_map(|index| self.defaults.example_value(key, index))
                        .collect::<Vec<_>>();
                    section.push_str(&i18n.sprintf(
                        "每项从以下候选值中选择一个，字段本身不要写成数组。%s",
                        &[json!(choices).to_string().into()],
                    ));
                } else {
                    section.push_str(
                        &i18n.sprintf("未另行指定时使用 %s", &[value.to_string().into()]),
                    );
                }
            }
            sections.push(section);
        }
        sections.push(i18n.__("以下仅为格式示例，请根据我的实际内容生成任务。").to_owned());
        sections.push(self.example_for(ImportFormat::Json, catalog, i18n));
        sections.join("\n\n")
    }
}
