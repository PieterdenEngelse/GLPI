Container config for `just test-install` (scripts/test-install.sh), passed
through environment variables so nothing system-wide is configured.

`policy.json` accepts any image: these are throwaway test containers built
from official distro images named in full in the script, run rootless, and
never published. It is not a policy for anything else.
