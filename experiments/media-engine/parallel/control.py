"""Isolate section culling from visibility reuse at the 17x17 preset."""
from bench import run
from quality import compare
from stats import read,write
run("control-17","cpu",17,512,flags=128)
write("control-quality","name frames changed pixels horizon middle foot center strong last",[
    compare("cpu-17-512","control-17","control17"),
    compare("control-17","fast-cpu-17-512","section17")])
