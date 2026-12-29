"""PPSSPP ONLY. SC reuse of the player's immutable terrain columns on urgent edits."""
from bench import run
from quality import compare
from stats import write

run("columns-quiet",flags=145)
run("columns-me",flags=144)
write("columns-quality","name frames changed pixels horizon middle foot center strong last",[
    compare("fixed-me","columns-me","columns"),
    compare("fixed-cpu","columns-me","columns-final")])
run("columns-repeat",flags=145)
run("columns-cpu","cpu",flags=145)
