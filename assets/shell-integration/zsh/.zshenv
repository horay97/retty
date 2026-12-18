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

if [[ -n "${RETTY_ZSH_ZDOTDIR+X}" ]]; then
    'builtin' 'export' ZDOTDIR="$RETTY_ZSH_ZDOTDIR"
    'builtin' 'unset' 'RETTY_ZSH_ZDOTDIR'
else
    'builtin' 'unset' 'ZDOTDIR'
fi

{
    'builtin' 'typeset' _retty_file=${ZDOTDIR-$HOME}"/.zshenv"
    [[ ! -r "$_retty_file" ]] || 'builtin' 'source' '--' "$_retty_file"
} always {
    if [[ -o 'interactive' ]]; then
        'builtin' 'typeset' _retty_file="${${(%):-%x}:A:h}"/retty-integration
        if [[ -r "$_retty_file" ]]; then
            'builtin' 'autoload' '-Uz' '--' "$_retty_file"
            "${_retty_file:t}"
            'builtin' 'unfunction' '--' "${_retty_file:t}"
        fi
    fi
    'builtin' 'unset' '_retty_file'
}
