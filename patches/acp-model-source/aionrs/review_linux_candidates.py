"""Admit two independently rebuilt, matching native candidates into source pins.

Run after reviewing the fixed source and both build logs. This edits repository
review data only; it never installs, publishes, executes or downloads a candidate.
The packaged sibling bridge is measured separately by the runtime factory.
"""
import argparse
import json
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from install_linux import digest, file_map, recipe_digest, review_record, verify_elf


def inspect(root, contract):
    if root.is_symlink() or not root.is_dir():
        raise ValueError('Candidate must be a real private runtime directory')
    actual = file_map(root)
    receipt = json.loads((root / 'build-receipt.json').read_text())
    target = receipt['target']
    machine = contract['targets'][target]
    expected = dict(contract['outputs'])
    expected.update({'libraries/' + name: False for name in contract['extra_libraries'][target]})
    if {name: row['executable'] for name, row in actual.items()} != expected:
        raise ValueError('Candidate file layout differs from the fixed recipe')
    for name in ('aionrs', 'aionrs-acp', 'rustcodegraph'):
        verify_elf(root / name, machine)
    measured = {name: value for name, value in actual.items() if name != 'build-receipt.json'}
    if receipt['files'] != measured or receipt['engine_sha256'] != digest(root / 'aionrs') or receipt['sha256'] != digest(root / 'aionrs-acp'):
        raise ValueError('Candidate receipt does not match measured bytes')
    for key in ('version', 'source_sha256', 'patches', 'prepared_tree_sha256'):
        if receipt[key] != contract[key]:
            raise ValueError('Candidate source differs from the reviewed recipe')
    if receipt['recipe_sha256'] != recipe_digest(contract) or receipt['compiler']['release'] != contract['toolchain']:
        raise ValueError('Candidate build differs from the fixed recipe')
    graph = json.loads((HERE / 'linux-rustcodegraph.json').read_text())
    graph_receipt = json.loads((root / 'rustcodegraph-receipt.json').read_text())
    if receipt['graph'] != graph_receipt:
        raise ValueError('Candidate graph receipts disagree')
    for key in ('source_sha256', 'patch_sha256', 'prepared_tree_sha256'):
        if graph_receipt[key] != graph[key]:
            raise ValueError('Candidate graph source differs from the reviewed recipe')
    if graph_receipt['sha256'] != digest(root / 'rustcodegraph') or graph_receipt['target'] != target:
        raise ValueError('Candidate graph bytes or target differ')
    return target, review_record(receipt, actual, target)


def review(first, second, contract):
    first, second = first.resolve(strict=True), second.resolve(strict=True)
    if first == second or first.is_relative_to(second) or second.is_relative_to(first):
        raise ValueError('Review requires two independent build directories')
    target, left = inspect(first, contract)
    other, right = inspect(second, contract)
    if target != other or left != right:
        raise ValueError('Independent native builds are not reproducible')
    # Static pins exclude the bridge and self-referential receipt. Both bridge
    # measurements are replaced only by the separately trusted packaged sibling.
    result = json.loads(json.dumps(contract))
    result['reviewed_files'][target] = left['reviewed_files'][target]
    result.setdefault('reviewed_receipts', {})[target] = left['reviewed_receipts'][target]
    if recipe_digest(result) != recipe_digest(contract):
        raise ValueError('Review changed source build inputs')
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--first', type=Path, required=True)
    parser.add_argument('--second', type=Path, required=True)
    parser.add_argument('--manifest', type=Path, default=HERE / 'linux.json')
    args = parser.parse_args()
    contract = json.loads(args.manifest.read_text())
    updated = review(args.first, args.second, contract)
    args.manifest.write_text(json.dumps(updated, indent=2) + '\n')


if __name__ == '__main__':
    main()
