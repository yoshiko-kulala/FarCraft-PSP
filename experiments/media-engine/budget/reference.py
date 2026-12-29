"""Replay the preserved ME-29 source if its no-capture series is absent."""
from metrics import root,base,out,write,fields,layout
from bench import run
if base==out/'reference':
    base.mkdir(exist_ok=True)
    for name,who,mask in [('columns-quiet','me',145),('columns-me','me',144),('fixed-cpu','cpu',144)]:
        run(name,who,flags=mask,directory=base,image=root/'build/ref29')
    write('reference/columns-quiet',fields,layout.iter_unpack((base/'columns-quiet.bin').read_bytes()))
