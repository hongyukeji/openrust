"""Full init acceptance from an isolated archive, through the shared Fortify HTTP fixture.

Run with postgres_acceptance.py or mysql_acceptance.py; start with a feature-free main binary in the exclusive target.
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import os
from auth.fortify_install import run

if __name__ == "__main__":
    os.environ["TEST_INIT_AUTH"] = "1"
    run()
