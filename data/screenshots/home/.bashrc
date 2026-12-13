export PS1='\[\e[1;34m\]\u@\h\[\e[0m\] \[\e[1;32m\]\w\[\e[0m\] \$ '
export LS_COLORS='di=1;34:ln=1;36:ex=1;32:*.rs=33:*.toml=35:*.md=36:*.log=37'
export GREP_COLORS='ms=1;31:fn=35:ln=32:se=36'
export CLICOLOR=1
alias ls='ls --color=auto'
alias grep='grep --color=auto'
PROMPT_COMMAND='printf "\033[2 q\033]7;file://%s%s\007\033]0;%s\007" "$HOSTNAME" "$PWD" "${PWD##*/}"'
