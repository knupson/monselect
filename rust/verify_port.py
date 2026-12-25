from pathlib import Path
import re
ROOT=Path(__file__).resolve().parent.parent
TESTS=ROOT/'tests/MonSelect.Core.Tests'
RUST=ROOT/'rust/monselect-core/tests'
def snake(name):
    name=re.sub(r'([A-Z]+)([A-Z][a-z])',r'\1_\2',name)
    return re.sub(r'([a-z0-9])([A-Z])',r'\1_\2',name).lower()
def inventory():
    rows=[]
    for source in sorted(TESTS.glob('*Tests.cs')):
        methods=re.findall(r'\[(?:Fact|Theory)\][\s\S]*?public (?:async Task|void) (\w+)\(',source.read_text(encoding='utf-8-sig'))
        target=RUST/(snake(source.stem)+'.rs')
        rust=target.read_text(encoding='utf-8-sig')
        for method in methods:
            name=snake(method)
            assert re.search(r'#\[test\]\s*fn '+name+r'\(',rust),(source.name,method)
            rows.append((source.name,method,target.name,name))
    assert len(rows)==256,len(rows)
    assert len({(r[2],r[3]) for r in rows})==256
    return rows
if __name__=='__main__':
    rows=inventory()
    for _,method,target,name in rows:
        assert f'`{method}` | `tests/{target}::{name}`' in (ROOT/'rust/PORTING.md').read_text(encoding='utf8'),method
    assert not any('#[ignore' in p.read_text(encoding='utf-8-sig') for p in RUST.glob('*.rs'))
    print('256 pruebas de C# vinculadas a 256 funciones Rust; ninguna ignorada.')
