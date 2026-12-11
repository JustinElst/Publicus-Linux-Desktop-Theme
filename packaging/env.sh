# Sourced by ./publicus and build-appimage.sh: makes sure cargo and a working
# C compiler are found.

[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"

if ! command -v cargo >/dev/null; then
	echo "Rust is needed to build the app. Install it from https://rustup.rs and run this again." >&2
	exit 1
fi

# The build compiles LibSass with `cc` and `c++`. If the `cc` on PATH is not a
# working compiler (a wrapper script, say), put the system's gcc in front of it.
if ! cc --version >/dev/null 2>&1 || ! c++ --version >/dev/null 2>&1; then
	if [ -x /usr/bin/gcc ] && [ -x /usr/bin/g++ ]; then
		shim="${XDG_CACHE_HOME:-$HOME/.cache}/publicus/cc"
		mkdir -p "$shim"
		ln -sf /usr/bin/gcc "$shim/cc"
		ln -sf /usr/bin/g++ "$shim/c++"
		PATH="$shim:$PATH"
	else
		echo "A C and C++ compiler (gcc and g++) are needed to build the app." >&2
		exit 1
	fi
fi
