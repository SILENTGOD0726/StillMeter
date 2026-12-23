"""Collect the locked Windows GNU application crate inventory (no network)."""
import json,subprocess,tomllib
from pathlib import Path
m=json.loads(subprocess.check_output(['cargo','metadata','--locked','--offline','--format-version','1','--filter-platform','x86_64-pc-windows-gnu']))
locked={(p['name'],p['version']):p.get('checksum') for p in tomllib.loads(Path('Cargo.lock').read_text())['package']}
notices=['StillMeter · Rust dependencies / Windows x64 GNU','Crate licenses as supplied with the pinned sources. Artwork is excluded.']
components=[]
for p in m['packages']:
    if not p['source']:continue
    n,v=p['name'],p['version']
    path=Path(p['manifest_path']).parent
    license=next(f for f in path.iterdir() if f.name.lower()=='license-mit')
    notices.extend(['',n+' '+v+'  |  '+p['license'],'https://crates.io/crates/'+n+'/'+v,license.read_text(encoding='utf8').strip()])
    components.append(dict(type='library',name=n,version=v,purl=f'pkg:cargo/{n}@{v}',hashes=[{'alg':'SHA-256','content':locked[n,v]}],licenses=[dict(expression=p['license'])]))
app=next(p for p in m['packages'] if p['name']=='stillmeter')
inventory={'bomFormat':'CycloneDX','specVersion':'1.5','version':1,'metadata':{'component':dict(type='application',name='StillMeter',version=app['version'])},'components':components}
Path('THIRD-PARTY-NOTICES.txt').write_text('\n'.join(notices)+'\n',encoding='utf8',newline='\n')
Path('SBOM.cdx.json').write_text(json.dumps(inventory,indent=2)+'\n',encoding='utf8',newline='\n')
print('Cargo components:',len(components))
