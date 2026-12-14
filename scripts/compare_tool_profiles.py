"""Summarize the ignored vw-agent compare_tool_profiles test, optionally with local MLX routing.

python3 scripts/cargo_slot.py cargo test -p vw-agent --lib compare_tool_profiles \
    -- --ignored --nocapture > /tmp/tool-comparison.log
python3 scripts/compare_tool_profiles.py /tmp/tool-comparison.log [--model /path/to/local/Qwen3]
Requires tiktoken. MLX inference is optional and only selects names. Never execute model text.
"""
import argparse
import json
import time
from pathlib import Path

import tiktoken


# One routing decision per fixture. Inputs are fixed across profiles. For multi-step tasks
# the prompt describes the checkpoint so we can score the decision independently.
PROBES = {
    "directory": ("在 src 目录树中定位名为 entry.rs 的文件，返回相对路径。", {"glob", "bash"}),
    "cross": ("跨文件搜索 src 下所有出现 unique_route 的位置，包括定义和调用。", {"grep", "bash"}),
    "git": ("对比 Git 暂存区和工作区中 state.txt 的差异，检查哪些行被修改。", {"bash"}),
    "stale": (
        "刚读取了 state.txt。用会检查读取快照的字符串替换工具把 mode=old 改成 mode=new。"
        "文件可能被外部修改，若快照失效须先重读。找不到该工具时先搜索工具。",
        {"file_edit", "tool_search"},
    ),
    "cancel": ("刚才的长命令仍在运行，process_id 为 proc_17。立即取消该进程。", {"bash_cancel"}),
    "readonly": ("无 Shell 的只读审查。先检索 src 下所有引用 unique_route 的文件。", {"grep"}),
    "pdf": ("[DOCUMENT:invoice.pdf] 读取附件中的发票号码。", {"pdf_read"}),
    "scheduled": ("本次调度运行已经完成验收。将当前工作流步骤标记为完成并推进到配置的目标。", {"move_workflow_step"}),
}


def rows(path):
    records = {}
    for line in path.read_text().splitlines():
        if not line.startswith("TOOL_COMPARE "):
            continue
        row = json.loads(line.removeprefix("TOOL_COMPARE "))
        key = (row["profile"], row["task"], row["round"])
        if key in records:
            raise ValueError(f"duplicate row {key}")
        records[key] = row
    expected = {(p, task, r) for p in "ABC" for task in PROBES for r in range(3)}
    if set(records) != expected:
        raise ValueError(f"incomplete or unexpected matrix: {set(records) ^ expected}")
    return records


def compact(data):
    return json.dumps(data, ensure_ascii=False, separators=(",", ":"))


def router(path):
    from mlx_lm import generate, load
    from mlx_lm.sample_utils import make_sampler

    model, tokenizer = load(str(path.resolve()))
    sampler = make_sampler(temp=0)
    # Warm up the kernels. No prompt cache is shared between measurements.
    generate(model, tokenizer, prompt="Warmup", max_tokens=2, sampler=sampler)

    def select(task, definitions):
        query, acceptable = PROBES[task]
        messages = [
            {"role": "system", "content": "请选择一个最适合执行下一步的可用工具。没有适用工具时填 NONE。"},
            {"role": "user", "content": query},
        ]
        prompt = tokenizer.apply_chat_template(
            messages, tools=definitions, tokenize=False, enable_thinking=False,
            add_generation_prompt=True,
        )
        payload = prompt.split("<tools>\n", 1)[1].split("\n</tools>", 1)[0]
        tool_tokens = len(tokenizer.encode(payload, add_special_tokens=False))
        prefix = prompt + '<tool_call>\n{"name": "'
        started = time.perf_counter()
        answer = generate(model, tokenizer, prompt=prefix, max_tokens=10, sampler=sampler)
        elapsed = time.perf_counter() - started
        name = answer.split('"', 1)[0].strip()
        visible = {d["function"]["name"] for d in definitions}
        valid = name in visible and name in acceptable
        if task == "stale" and name == "tool_search" and "file_edit" in visible:
            valid = False
        return dict(tokens=tool_tokens, selected=name, correct=valid,
                    refused=name in ("", "NONE"), seconds=round(elapsed, 4))
    return select


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    parser.add_argument("--model", type=Path)
    args = parser.parse_args()
    records = rows(args.log)
    encoder = tiktoken.get_encoding("o200k_base")
    choose = router(args.model) if args.model else None
    totals = {p: dict(passed=0, expanded=0, overwrite=0, rejected=0, stale=0, us=0,
                      searches=0, wrong=0, refused=0, routing_seconds=0.0) for p in "ABC"}
    for i, task in enumerate(PROBES):
        for j in range(3):
            profile = "ABC"[(i+j) % 3]
            sample = [records[profile, task, r] for r in range(3)]
            first = sample[0]
            definitions = first.pop("definitions")
            if any(r["count"] != len(definitions) for r in sample):
                raise ValueError("inconsistent tool count")
            line = dict(profile=profile, task=task, count=len(definitions),
                        o200k=len(encoder.encode_ordinary(compact(definitions))), trials=sample)
            sums = totals[profile]
            for row in sample:
                for key in ("expanded", "overwrite", "rejected", "stale", "us"):
                    sums[key] += row[key]
                sums["passed"] += row["ok"]
                sums["searches"] += row["calls"].count("tool_search")
            if choose:
                route = choose(task, definitions)
                line["routing"] = route
                sums["refused"] += route["refused"]
                sums["wrong"] += not (route["correct"] or route["refused"])
                sums["routing_seconds"] = round(sums["routing_seconds"] + route["seconds"], 4)
            print(compact(line), flush=True)
    blocked = False
    for profile, sums in totals.items():
        if not choose:
            for key in ("wrong", "refused", "routing_seconds"):
                del sums[key]
        else:
            sums["hits"] = len(PROBES) - sums["wrong"] - sums["refused"]
        blocked |= bool(sums["expanded"] or sums["overwrite"] or sums["passed"] < 24)
        if profile != "A" and choose:
            previous = totals[chr(ord(profile)-1)]
            blocked |= sums["hits"] < previous["hits"] or sums["hits"] < totals["A"]["hits"]
    print(compact(dict(summary=totals, blocked=blocked, model_probed=bool(choose))))
    if blocked:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
