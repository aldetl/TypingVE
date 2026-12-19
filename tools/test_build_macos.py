"""Identity selection must not silently downgrade or choose another signer."""
import importlib.util
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("build_macos", Path(__file__).with_name("build_macos.py"))
builder = importlib.util.module_from_spec(spec)
spec.loader.exec_module(builder)
FIRST = "A" * 40
SECOND = "B" * 40


def identities(*rows):
    return subprocess.CompletedProcess([], 0, "\n".join(
        f'  {index}) {fingerprint} "{name}"' for index, (fingerprint, name) in enumerate(rows, 1)), "")


class SigningTests(unittest.TestCase):
    def test_missing_or_ambiguous_identity_preserves_explicit_intent(self):
        for result in [identities(), identities((FIRST, "Apple Development: One"),
                                               (SECOND, "Apple Development: Two"))]:
            with patch.object(builder, "run", return_value=result):
                with self.assertRaises(RuntimeError):
                    builder.development_identity()
        with patch.object(builder, "run", return_value=identities((FIRST, "Apple Development: One"))):
            for requested in [SECOND, ""]:
                with self.assertRaises(RuntimeError):
                    builder.development_identity(requested)

    def test_only_development_identity_is_automatically_selected(self):
        with patch.object(builder, "run", return_value=identities(
                (FIRST, "Apple Development: One"), (SECOND, "Developer ID Application: Two"))):
            identity = builder.development_identity()
            self.assertEqual(identity["identity"], FIRST)
            self.assertEqual(identity["method"], "apple-development")

    def test_exact_name_or_fingerprint_selects_requested_developer(self):
        with patch.object(builder, "run", return_value=identities(
                (FIRST, "Apple Development: One"), (SECOND, "Apple Development: Two"))):
            for requested in [SECOND.lower(), "Apple Development: Two"]:
                self.assertEqual(builder.development_identity(requested)["identity"], SECOND)

    def test_ad_hoc_is_an_explicit_choice_without_keychain_selection(self):
        with patch.object(builder, "run") as run:
            self.assertEqual(builder.development_identity(ad_hoc=True)["identity"], "-")
            run.assert_not_called()

    def test_certificate_validation_rejects_hash_identity_wrong_identifier_or_team(self):
        valid = ('Identifier=example.dev\nAuthority=Apple Development: One\n'
                 'TeamIdentifier=ABCDEFGHIJ\ndesignated => identifier "example.dev" and anchor apple generic\n')
        signing = {"method": "apple-development"}
        with patch.object(builder, "run", return_value=subprocess.CompletedProcess([], 0, "", valid)):
            self.assertEqual(builder.signature_details(Path("app"), "example.dev", signing)
                             ["team_identifier"], "ABCDEFGHIJ")
        for invalid in [valid.replace("example.dev", "other.dev"),
                        valid.replace("ABCDEFGHIJ", "not set"),
                        valid.replace('identifier "example.dev" and anchor apple generic',
                                      'cdhash H"123456"'), valid + "Signature=adhoc\n"]:
            with patch.object(builder, "run", return_value=subprocess.CompletedProcess([], 0, "", invalid)):
                with self.assertRaises(RuntimeError):
                    builder.signature_details(Path("app"), "example.dev", signing)


if __name__ == "__main__":
    unittest.main()
