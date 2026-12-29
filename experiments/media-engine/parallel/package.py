"""Pack only the PPSSPP ONLY report and supporting measurements for offline viewing."""
from bench import out,root
import hashlib
from zipfile import ZipFile, ZIP_DEFLATED, ZIP_STORED

files=[out/'index.html',root/'docs/research/me/overview.md',root/'docs/research/me/parallel.md',
       root/'docs/research/me/ppsspp.md']
for pattern in ('*.csv','*.txt','PPSSPP_ONLY-*.mp4','PPSSPP_ONLY-*.png','*.log'):
    files.extend(sorted(out.glob(pattern)))
for folder in ['interactive','extra-input','columns-input']:
    files.extend(sorted((out/folder).glob('*.png')))
def digest(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()
with ZipFile(out/'PPSSPP_ONLY-report.zip','w') as archive:
    hashes=[]
    for path in files:
        if path.suffix=='.log' and not path.name.startswith(('regression','interactive','extra','tests','fixed-tests','columns-tests','columns-interactive','engine-lab','late','window')):
            continue
        rel=str(path.relative_to(root))
        archive.write(path,rel,compress_type=ZIP_STORED if path.suffix in ('.png','.mp4') else ZIP_DEFLATED)
        hashes.append(digest(path)+'  '+rel)
    archive.writestr('SHA256SUMS','\n'.join(hashes)+'\n')
    archive.writestr('README.txt','PPSSPP ONLY\n展開後に results/parallel/index.html を開いてください。\n数値は PC と PPSSPP での測定です。\n')
with ZipFile(out/'PPSSPP_ONLY-report.zip') as z:
    assert z.testzip() is None
print('Offline report',len(hashes),'files')
