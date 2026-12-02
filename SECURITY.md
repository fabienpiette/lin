# Security

`lin` handles a Linear API key and prints text written by other people, so two kinds of bug
matter most: anything that could leak the key (to output, logs or another host), and any way for
issue text to reach the terminal as control sequences.

Please report a vulnerability privately through GitHub's
[security advisories](https://github.com/fabienpiette/lin/security/advisories/new), not in a
public issue.
