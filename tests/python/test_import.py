import beresta


def test_version_comes_from_the_engine():
    version = beresta.__version__

    assert version == "0.1.0"
