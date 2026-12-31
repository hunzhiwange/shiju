use iced::widget::svg;
use once_cell::sync::Lazy;
use std::collections::HashMap;

static PROVIDER_ICONS: Lazy<HashMap<&'static str, svg::Handle>> = Lazy::new(|| {
    macro_rules! insert_provider {
        ($m:ident, $id:literal) => {
            $m.insert(
                $id,
                svg::Handle::from_memory(
                    super::named_icons::embedded_icon_svg_bytes(concat!("provider/", $id, ".svg"))
                        .expect(concat!("Provider icon missing in named icon table: ", $id)),
                ),
            );
        };
    }

    let mut m: HashMap<&'static str, svg::Handle> = HashMap::new();

    insert_provider!(m, "abacus");
    insert_provider!(m, "agent");
    insert_provider!(m, "aihubmix");
    insert_provider!(m, "alibaba");
    insert_provider!(m, "alibaba-cn");
    insert_provider!(m, "anthropic");
    insert_provider!(m, "azure");
    insert_provider!(m, "azure-cognitive-services");
    insert_provider!(m, "bailing");
    insert_provider!(m, "baseten");
    insert_provider!(m, "cerebras");
    insert_provider!(m, "chutes");
    insert_provider!(m, "cloudflare-ai-gateway");
    insert_provider!(m, "cloudflare-workers-ai");
    insert_provider!(m, "cohere");
    insert_provider!(m, "cortecs");
    insert_provider!(m, "deepinfra");
    insert_provider!(m, "deepseek");
    insert_provider!(m, "fastrouter");
    insert_provider!(m, "fireworks-ai");
    insert_provider!(m, "friendli");
    insert_provider!(m, "github-copilot");
    insert_provider!(m, "github-models");
    insert_provider!(m, "google");
    insert_provider!(m, "google-vertex");
    insert_provider!(m, "google-vertex-anthropic");
    insert_provider!(m, "groq");
    insert_provider!(m, "helicone");
    insert_provider!(m, "huggingface");
    insert_provider!(m, "iflowcn");
    insert_provider!(m, "inception");
    insert_provider!(m, "inference");
    insert_provider!(m, "io-net");
    insert_provider!(m, "kimi-for-coding");
    insert_provider!(m, "llama");
    insert_provider!(m, "lmstudio");
    insert_provider!(m, "lucidquery");
    insert_provider!(m, "minimax");
    insert_provider!(m, "minimax-cn");
    insert_provider!(m, "mistral");
    insert_provider!(m, "modelscope");
    insert_provider!(m, "moonshotai");
    insert_provider!(m, "moonshotai-cn");
    insert_provider!(m, "morph");
    insert_provider!(m, "nano-gpt");
    insert_provider!(m, "nebius");
    insert_provider!(m, "nvidia");
    insert_provider!(m, "ollama-cloud");
    insert_provider!(m, "openai");
    insert_provider!(m, "openrouter");
    insert_provider!(m, "ovhcloud");
    insert_provider!(m, "perplexity");
    insert_provider!(m, "poe");
    insert_provider!(m, "requesty");
    insert_provider!(m, "sap-ai-core");
    insert_provider!(m, "scaleway");
    insert_provider!(m, "siliconflow");
    insert_provider!(m, "siliconflow-cn");
    insert_provider!(m, "submodel");
    insert_provider!(m, "synthetic");
    insert_provider!(m, "togetherai");
    insert_provider!(m, "upstage");
    insert_provider!(m, "v0");
    insert_provider!(m, "venice");
    insert_provider!(m, "vercel");
    insert_provider!(m, "vultr");
    insert_provider!(m, "wandb");
    insert_provider!(m, "xai");
    insert_provider!(m, "xiaomi");
    insert_provider!(m, "zai");
    insert_provider!(m, "zai-coding-plan");
    insert_provider!(m, "zenmux");
    insert_provider!(m, "zhipuai");
    insert_provider!(m, "zhipuai-coding-plan");

    m
});

pub fn get_provider_icon(provider_id: &str) -> svg::Handle {
    find_provider_icon(provider_id)
        .or_else(|| PROVIDER_ICONS.get("agent").cloned())
        .expect("Provider icon missing in assets map")
}

pub fn find_provider_icon(provider_id: &str) -> Option<svg::Handle> {
    PROVIDER_ICONS.get(provider_id).cloned()
}
#[cfg(test)]
#[path = "provider_icons_tests.rs"]
mod provider_icons_tests;
