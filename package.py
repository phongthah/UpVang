"""Usage: python package.py ModX_HTeam_AutoUpSMPro_v262_Beta.zip UpVang-engine-manager.zip UpVang_v262_Win64.zip"""
import hashlib, sys, struct, zipfile
from pathlib import Path
from zipfile import ZipFile
original,built,target=map(Path,sys.argv[1:])
assert hashlib.sha256(original.read_bytes()).hexdigest()=='1da8836ac6d1472f2046bbf422c0daf3db1e73661ddec9bee1124e397f05bf84'
def digest(b): return hashlib.sha256(b).hexdigest()
def verify_exe(buf):
    offset=struct.unpack_from('<I',buf,60)[0]
    assert buf[:2]==b'MZ' and buf[offset:offset+6]==b'PE\x00\x00\x64\x86'
    assert struct.unpack_from('<H',buf,offset+24)[0]==0x20b
docs=Path(__file__).resolve().parent
hashes={}
with ZipFile(original) as z, ZipFile(built) as b:
    assert z.testzip() is None and b.testzip() is None
    names={k.replace(chr(92),'/'): k for k in z.namelist()}
    binaries=['ModX_HTeam_AutoUpSMPro.exe','game/nro-swarm.exe']
    files=[k for k in names if k.startswith('game/assets/') and not k.endswith('/')]
    assert len(files)>2800 and len(set(k.lower() for k in files))==len(files)
    print('Assets:',len(files))
    with ZipFile(target,'x',compression=zipfile.ZIP_DEFLATED,compresslevel=6) as dest:
        def add(k,data):
            assert not k.startswith('/') and '..' not in k.split('/') and ':' not in k
            assert k not in hashes
            if k.endswith('.exe'):
                verify_exe(data)
                print(k,len(data),digest(data))
            hashes[k]=digest(data)
            dest.writestr(k,data)
        for name in binaries:
            data=b.read(name)
            assert data!=z.read(names[name])
            add(name,data)
        for name in ['game/nro-client.exe',*files]:
            add(name,z.read(names[name]))
        for name in ['HUONG_DAN.txt','KIEM_THU.md']:
            add(name,(docs/name).read_text(encoding='utf-8').replace('\n','\r\n').encode('utf-8-sig'))
        add('TaiLieu/HDSD_goc_v262.md',z.read('HDSD.md'))
        add('SHA256.txt',''.join(f'{v}  {k}\r\n' for k,v in hashes.items() if k.endswith('.exe')).encode())
with ZipFile(target) as z:
    assert z.testzip() is None and len(z.namelist())==len(hashes)
    for k,v in hashes.items(): assert digest(z.read(k))==v
print(target,target.stat().st_size,digest(target.read_bytes()),len(hashes),'files verified')
