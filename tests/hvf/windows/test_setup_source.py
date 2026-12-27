import hashlib
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import setup_source as source


class SourceTests(unittest.TestCase):
    def test_catalog_binds_arch_name_size_and_hash(self):
        with tempfile.TemporaryDirectory(dir=source.TARGET) as folder, patch.object(source, "LAB", Path(folder)):
            lab = Path(folder)
            esd = lab / "test-arm64.esd"
            catalog = lab / "products.xml"
            data = b"fake installer data"
            record = (f"<File><FileName>{esd.name}</FileName><Architecture>ARM64</Architecture>"
                      f"<Size>{len(data)}</Size><Sha1>{hashlib.sha1(data).hexdigest()}</Sha1></File>")
            esd.write_bytes(data)
            # Consumer products can refer to a single ESD under multiple editions.
            catalog.write_text("<Files>"+record+record+"</Files>")
            checksum = hashlib.sha256(catalog.read_bytes()).hexdigest()
            self.assertEqual(source.identify(esd,catalog,checksum)["sha256"], hashlib.sha256(data).hexdigest())
            with self.assertRaises(ValueError):
                source.identify(esd,catalog,"0"*64)
            unfinished = lab / (esd.name + ".aria2")
            unfinished.touch()
            with self.assertRaises(ValueError):
                source.identify(esd,catalog,checksum)
            unfinished.unlink()
            esd.write_bytes(data[::-1])
            with self.assertRaises(ValueError):
                source.identify(esd,catalog,checksum)
            esd.write_bytes(data)
            catalog.write_text("<Files>"+record.replace("ARM64","AMD64")+"</Files>")
            with self.assertRaises(ValueError):
                source.identify(esd,catalog,hashlib.sha256(catalog.read_bytes()).hexdigest())

    def test_edition_and_boot_arch_are_not_guessed_from_index(self):
        def row(i, edition, arch=12):
            return (f'<IMAGE INDEX="{i}"><WINDOWS><EDITIONID>{edition}</EDITIONID>'
                    f'<ARCH>{arch}</ARCH></WINDOWS></IMAGE>')
        xml = "<WIM>"+row(1,"Metadata")+row(2,"WindowsPE")+row(3,"WindowsPE")
        xml += row(4,"Core")+row(5,"Professional")+"</WIM>"
        self.assertEqual(source.images(xml.encode("utf-16"),"Professional"),5)
        for bad in (xml.replace("Professional","Other"),xml.replace("Core","Professional"),
                    xml.replace(">12<",">9<"),xml.replace("WindowsPE","Core"),
                    xml.replace('INDEX="2"','INDEX="1"')):
            with self.assertRaises(ValueError):
                source.images(bad,"Professional")


if __name__ == "__main__":
    unittest.main()
