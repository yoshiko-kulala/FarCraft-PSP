"""PPSSPP ONLY. Release checks for the bounded worker and interactive profile."""
from bench import run, out, root
from quality import compare
from stats import write
import sys

def standard():
    for v in ['me','cpu']:
        run("fixed-"+v,v,flags=144)
    write("fixed-quality","name frames changed pixels horizon middle foot center strong last",[
        compare('cpu-13-512','fixed-cpu','fixed-cpu'),
        compare('fixed-cpu','fixed-me','fixed-final'),
        compare('fast-me-13-512','fixed-me','fixed-worker')])
    for v in ['me','cpu']:
        run("fixed-quiet-"+v,v,flags=145)

def repeat():
    for v in ["cpu","me"]:
        run("repeat-quiet-"+v,v,flags=145)

def interactive(series="fixed"):
    sys.path.insert(0,str(root/'experiments/media-engine/integration'))
    import buttons
    buttons.build=root/'build'/series
    buttons.out=out/('interactive' if series=='fixed' else 'columns-input')
    buttons.out.mkdir(exist_ok=True)
    for v in (['me','cpu'] if series=='fixed' else ['me']):
        buttons.exercise(v)
        buttons.exercise(v,True)

if __name__=="__main__":
    for stage in sys.argv[1:]:
        {"standard":standard,"interactive":interactive,"repeat":repeat,"columns":lambda:interactive("columns")}[stage]()
