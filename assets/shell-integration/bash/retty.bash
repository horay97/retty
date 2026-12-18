# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU General Public License as published by
# the Free Software Foundation, either version 3 of the License, or
# (at your option) any later version.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
# GNU General Public License for more details.
#
# You should have received a copy of the GNU General Public License
# along with this program.  If not, see <http://www.gnu.org/licenses/>.

if [[ "$-" != *i* ]]; then builtin return; fi

if [ -n "$RETTY_BASH_INJECT" ]; then
  builtin declare __retty_bash_flags="$RETTY_BASH_INJECT"
  builtin declare __retty_script="$ENV"
  builtin unset ENV RETTY_BASH_INJECT

  if [[ -n "$RETTY_BASH_ENV" ]]; then
    builtin export ENV=$RETTY_BASH_ENV
    builtin unset RETTY_BASH_ENV
  fi

  builtin set +o posix
  builtin shopt -u inherit_errexit 2>/dev/null

  if [[ -n "$RETTY_BASH_UNEXPORT_HISTFILE" ]]; then
    builtin export -n HISTFILE
    builtin unset RETTY_BASH_UNEXPORT_HISTFILE
  fi

  __retty_drop_late_init() {
    [[ ${PROMPT_COMMAND[1]-} == "__retty_late_init 2>/dev/null" ]] || builtin return 0
    builtin unset 'PROMPT_COMMAND[1]'
    if (( ${#PROMPT_COMMAND[@]} == 0 )); then
      builtin unset PROMPT_COMMAND
    elif [[ ${!PROMPT_COMMAND[*]} == 0 ]]; then
      builtin local value="${PROMPT_COMMAND[0]}" attributes="${PROMPT_COMMAND@a}"
      builtin unset PROMPT_COMMAND
      PROMPT_COMMAND=$value
      [[ $attributes == *x* ]] && builtin export PROMPT_COMMAND
    else
      PROMPT_COMMAND=("${PROMPT_COMMAND[@]}")
    fi
  }

  __retty_late_init() {
    __retty_drop_late_init
    builtin unset -f __retty_late_init __retty_drop_late_init
    builtin unset __retty_rcfile __retty_bash_flags RETTY_BASH_RCFILE
    builtin local script="$__retty_script"
    builtin unset __retty_script
    builtin source "$script"
    __retty_hook
  }

  if (( BASH_VERSINFO[0] > 5 || (BASH_VERSINFO[0] == 5 && BASH_VERSINFO[1] >= 1) )); then
    PROMPT_COMMAND[1]="__retty_late_init 2>/dev/null"
  fi

  if builtin shopt -q login_shell; then
    if [[ $__retty_bash_flags != *"--noprofile"* ]]; then
      [ -r /etc/profile ] && builtin source "/etc/profile"
      for __retty_rcfile in "$HOME/.bash_profile" "$HOME/.bash_login" "$HOME/.profile"; do
        [ -r "$__retty_rcfile" ] && {
          builtin source "$__retty_rcfile"
          break
        }
      done
    fi
  else
    if [[ $__retty_bash_flags != *"--norc"* ]]; then
      for __retty_rcfile in /etc/bash.bashrc /etc/bash/bashrc /etc/bashrc; do
        [ -r "$__retty_rcfile" ] && {
          builtin source "$__retty_rcfile"
          break
        }
      done
      if [[ -z "$RETTY_BASH_RCFILE" ]]; then RETTY_BASH_RCFILE="$HOME/.bashrc"; fi
      [ -r "$RETTY_BASH_RCFILE" ] && builtin source "$RETTY_BASH_RCFILE"
    fi
  fi

  __retty_drop_late_init
  builtin unset -f __retty_late_init __retty_drop_late_init
  builtin unset __retty_rcfile
  builtin unset __retty_bash_flags
  builtin unset __retty_script
  builtin unset RETTY_BASH_RCFILE
fi

if (( BASH_VERSINFO[0] < 4 || (BASH_VERSINFO[0] == 4 && BASH_VERSINFO[1] < 4) )); then builtin return; fi

_retty_executing=""
_retty_last_reported_cwd=""

function __retty_precmd() {
  builtin local ret="${1:-$?}"
  if test "$_retty_executing" != "0"; then
    _RETTY_SAVE_PS1="$PS1"
    _RETTY_SAVE_PS2="$PS2"

    PS1='\[\e]133;P;k=i\a\]'$PS1'\[\e]133;B\a\]'
    PS2='\[\e]133;P;k=s\a\]'$PS2'\[\e]133;B\a\]'

    if [[ "$PS1" == *"\n"* ]]; then
      PS1="${PS1//\\n/\\n$'\\[\\e]133;P;k=s\\a\\]'}"
    fi
  fi

  if test "$_retty_executing" != ""; then
    builtin printf "\e]133;D;%s\a" "$ret"
  fi

  if [[ -n "${BLE_VERSION-}" ]]; then
    builtin printf "\e]133;P;k=i\a"
  else
    builtin printf "\e]133;A;cl=line\a"
  fi

  if [[ "$_retty_last_reported_cwd" != "$PWD" ]]; then
    _retty_last_reported_cwd="$PWD"
    builtin printf "\e]7;kitty-shell-cwd://%s%s\a" "${HOSTNAME//[[:cntrl:]]/}" "${PWD//[[:cntrl:]]/}"
  fi

  _retty_executing=0
}

function __retty_preexec() {
  builtin local LC_ALL=C cmd="$1" url="" c i n
  PS1="$_RETTY_SAVE_PS1"
  PS2="$_RETTY_SAVE_PS2"
  for (( i = 0; i < ${#cmd}; i++ )); do
    c=${cmd:i:1}
    case $c in
      [a-zA-Z0-9._~/-]) url+=$c ;;
      *) builtin printf -v n '%d' "'$c"; builtin printf -v c '%%%02X' $(( n & 255 )); url+=$c ;;
    esac
  done
  builtin printf "\e]133;C;cmdline_url=%s\a" "$url"
  _retty_executing=1
}

__retty_preexec_hook() {
  builtin local cmd
  cmd=$(LC_ALL=C HISTTIMEFORMAT='' builtin history 1)
  cmd="${cmd#*[[:digit:]][* ] }"
  [[ -n "$cmd" ]] && __retty_preexec "$cmd"
}

__retty_restore_status() {
  builtin return "$1"
}

__retty_hook() {
  builtin local ret="${__retty_status:-$?}"
  builtin unset __retty_status
  __retty_precmd "$ret"

  if [[ "${PS0-}" != *"__retty_preexec_hook"* ]]; then
    if (( BASH_VERSINFO[0] > 5 || (BASH_VERSINFO[0] == 5 && BASH_VERSINFO[1] >= 3) )); then
      PS0+='${ __retty_preexec_hook; }'
    else
      PS0+='$(__retty_preexec_hook >/dev/tty)'
    fi
  fi
}

if [[ "${PROMPT_COMMAND[*]:-}" != *"__retty_hook 2>/dev/null"* ]]; then
  if [[ -z "${PROMPT_COMMAND[*]}" ]]; then
    if (( BASH_VERSINFO[0] > 5 || (BASH_VERSINFO[0] == 5 && BASH_VERSINFO[1] >= 1) )); then
      PROMPT_COMMAND=("__retty_hook 2>/dev/null")
    else
      PROMPT_COMMAND="__retty_hook 2>/dev/null"
    fi
  elif [[ $(builtin declare -p PROMPT_COMMAND 2>/dev/null) == "declare -a"* ]]; then
    PROMPT_COMMAND+=("__retty_hook 2>/dev/null")
  else
    PROMPT_COMMAND='__retty_status=$?;if builtin declare -F __retty_restore_status >/dev/null;then __retty_restore_status "$__retty_status";else (exit "$__retty_status");fi;'"${PROMPT_COMMAND}"
    [[ "${PROMPT_COMMAND}" =~ (\;[[:space:]]*|$'\n')$ ]] || PROMPT_COMMAND+=";"
    PROMPT_COMMAND+="__retty_hook 2>/dev/null"
  fi
fi
