import pinax


def test_version_comes_from_the_engine():
    version = pinax.__version__

    assert version == "0.1.0"
