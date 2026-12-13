from context import littleR
from littleR.requirement import Requirement

from context_requirement import *
from context_files import *


def test_init_new_requirement(customer_file, requirement_data, requirement_yaml):
    data = requirement_data["new_requirement"]
    yaml = requirement_yaml["new_requirement"]
    req = Requirement.factory(customer_file, data)
    relative_path = os.path.relpath(req.path(), os.getcwd()).replace("\\", "/")
    assert relative_path == "test/support/file/customer.yaml"
    assert req.index == "new1"
    assert req.enabled == True
    assert req.type == "customer"
    assert req.title == "This is a title"
    assert req.requirement == "The requirement shall be this."
    assert req.is_new() == True
    assert req.int_index() == 1
    assert req.is_customer() == True
    assert str(req) == "Requirement(new1)"
    compare_text(req.to_yaml(), yaml)
    assert req.to_yaml() == yaml


def test_init_requirement(software_file, requirement_data, requirement_yaml):
    data = requirement_data["requirement"]
    yaml = requirement_yaml["requirement"]
    req = Requirement.factory(software_file, data)
    relative_path = os.path.relpath(req.path(), os.getcwd()).replace("\\", "/")
    assert relative_path == "test/support/file/software.yaml"
    relative_path = req.rel_path().replace("\\", "/")
    assert relative_path == "test/support/file/software.yaml"
    assert req.index == "r00000045"
    assert req.enabled == True
    assert req.type == "software"
    assert req.title == "Software Title"
    assert req.requirement == "The software shall be this."
    assert req.description == "This is a description."
    assert req.assumptions == "These are the assumptions."
    assert req.component == "software component"
    assert req.label == {"label1", "label2"}
    assert req.parent_idx == {"r00000001"}
    assert req.child_idx == {"r00000002", "r00000003"}
    assert req.related_idx == {"r00000004", "r00000005"}
    assert req.is_new() == False
    assert req.is_customer() == False
    assert req.int_index() == 45
    assert str(req) == "Requirement(r00000045)"
    compare_text(req.to_yaml(), yaml)
    assert req.to_yaml() == yaml

def test_requirement_dict(software_file, customer_file, requirement_data):
    data = requirement_data["requirement"]
    req = Requirement.factory(software_file, data)
    req_dict = req.to_dict()
    relative_path = os.path.relpath(req_dict["path"], os.getcwd()).replace("\\", "/")
    assert relative_path == "test/support/file/software.yaml"
    assert req_dict["index"] == "r00000045"
    assert req_dict["enabled"] == True
    assert req_dict["type"] == "software"
    assert req_dict["title"] == "Software Title"
    assert req_dict["requirement"] == "The software shall be this."
    assert req_dict["description"] == "This is a description."
    assert req_dict["assumptions"] == "These are the assumptions."
    assert req_dict["component"] == "software component"
    assert req_dict["label"] == {"label1", "label2"}
    assert req_dict["parent_idx"] == {"r00000001"}
    assert req_dict["child_idx"] == {"r00000002", "r00000003"}
    assert req_dict["related_idx"] == {"r00000004", "r00000005"}

    copy_req = Requirement.factory(customer_file, req_dict)
    relative_path = os.path.relpath(copy_req.path(), os.getcwd()).replace("\\", "/")
    assert relative_path == "test/support/file/customer.yaml"
    assert req.index == copy_req.index
    assert req.type == copy_req.type
    assert req.title == copy_req.title
    assert req.requirement == copy_req.requirement
    assert req.description == copy_req.description
    assert req.assumptions == copy_req.assumptions
    assert req.component == copy_req.component
    assert req.label == copy_req.label
    assert req.parent_idx == copy_req.parent_idx
    assert req.child_idx == copy_req.child_idx
    assert req.related_idx == copy_req.related_idx
    


def test_requirement_methods(software_file, requirement_data):
    data = requirement_data["requirement"]
    other_data = requirement_data["new_requirement"]
    req = Requirement.factory(software_file, data)
    other_req = Requirement.factory(software_file, other_data)

    empty_req = Requirement.factory(software_file)
    assert empty_req.index == ""

    req.delete_label("label1")

    assert req.labels() == ["label2"]
    req.add_label("label3")
    assert req.labels() == ["label2", "label3"]
    req.add_label("label1")
    assert req.labels() == [ "label1", "label2", "label3"] # sorted

    assert req.has_relationship("r00000001") == True
    assert req.has_relationship("r00000002") == True
    assert req.has_relationship("r00000004") == True

    assert req.add_relationship("r00000007", "parent") == ["r00000007", "r00000045"]
    assert req.add_relationship("r00000008", "child") == ["r00000008", "r00000045"]
    assert req.add_relationship("r00000009", "related") == ["r00000009", "r00000045"]

    assert req.delete_relationship("r00000007") == []
    assert req.delete_relationship("r00000008") == []
    assert req.delete_relationship("r00000009") == []

    req.add_relationship("new1", "parent")
    req.parent.append(other_req)
    assert req.delete_relationship("new1") == ["new1", "r00000045"]
    req.add_relationship("new1", "child")
    req.child.append(other_req)
    assert req.delete_relationship("new1") == ["new1", "r00000045"]
    req.add_relationship("new1", "related")
    req.related.append(other_req)
    assert req.delete_relationship("new1") == ["new1", "r00000045"]

def test_requirement_methods_negative(software_file, requirement_data):
    data = requirement_data["requirement"]
    req = Requirement.factory(software_file, data)

    with pytest.raises(TypeError):
        Requirement.factory(None)
    with pytest.raises(TypeError):
        Requirement.factory("Invalid Path")
    with pytest.raises(TypeError):
        Requirement.factory(42)
    with pytest.raises(TypeError):
        Requirement.factory(software_file, "")
    with pytest.raises(TypeError):
        Requirement.factory(software_file, [])
    with pytest.raises(TypeError):
        Requirement.factory(software_file, 42)
        
    with pytest.raises(TypeError):
        req.set_path()
    with pytest.raises(TypeError):
        req.set_path(42)
    with pytest.raises(ValueError):
        req.set_path("invalid_path:?")

    labels = req.labels()

    req.add_label(42)
    req.add_label(None)
    req.add_label("")
    req.add_label("________10________20________30________40_")
    assert len(labels) == len(req.labels())

    req.delete_label("")
    req.delete_label(42)
    req.delete_label(["label1", "label2"])
    assert len(labels) == len(req.labels())

    assert req.has_relationship(42) == False
    assert req.has_relationship("42") == False
    assert req.has_relationship(None) == False

    assert req.add_relationship(42,42) == []
    assert req.add_relationship("00000001",42) == []
    assert req.add_relationship("r00000001",42) == []
    assert req.add_relationship("r00000001","42") == []
    assert req.add_relationship("r00000001","parent") == []

    assert req.delete_relationship(42) == []

    with pytest.raises(TypeError):
        req.update_from_dict(None)
    with pytest.raises(TypeError):
        req.update_from_dict(set())

    assert (req == 10) == False

valid_index_data = [
    # index, expected
    ("r00000000", True),
    ("r00000001", True),
    ("r00000020", True),
    ("r00000300", True),
    ("r00004000", True),
    ("r00050000", True),
    ("r00600000", True),
    ("r07000000", True),
    ("r80000000", True),
    ("r99999999", True),
    ("r0", False),
    ("r00", False),
    ("r000", False),
    ("r0000", False),
    ("r00000", False),
    ("r000000", False),
    ("r0000000", False),
    ("r000000000", False),
    ("r0000000000", False),
    ("r00000000000", False),
    ("r000000000000", False),
    ("q00000001", False),
    ("!00000001", False),
    ("r-0000001", False),
    ("r000-0001", False),
    ("00000001", False),
    ("r0x000001", False),
    ("r-0000001", False),
    ("r00000001x", False),
    ("r00000001!", False),
    ("r00000001 ", False),
    (" r00000001", False),
    ("", False),
    ("1", False),
    ("r", False),
    (42, False),
    (["r00000001"], False),
    ({}, False),
    (None, False),
]


@pytest.mark.parametrize("index, expected", valid_index_data)
def test_valid_index(index, expected):
    assert Requirement.valid_index(index) == expected


new_index_data = [
    # index, expected
    ("new0", True),
    ("new1", True),
    ("new20", True),
    ("new3000", True),
    ("r00000001", False),
    ("r001", False),
    ("newA", False),
    ("new-1", False),
    ("new", False),
    ("n", False),
    ("", False),
    ("1", False),
    ("neq1", False),
    (10, False),
    (("new1", "new2"), False),
    (["new1"], False),
    (["new1", "new2"], False),
    ({"new1", "new2"}, False),
    ({"new1": "new2"}, False),
]


@pytest.mark.parametrize("index, expected", new_index_data)
def test_is_new_index(index, expected):
    assert Requirement.is_new_index(index) == expected


get_int_index_data = [
    # index, expected
    ("new0", 0),
    ("new1", 1),
    ("new20", 20),
    ("new3000", 3000),
    ("new1234567890", 1234567890),
    ("r00000000", 0),
    ("r00000001", 1),
    ("r00000020", 20),
    ("r00000300", 300),
    ("r00004000", 4000),
    ("r00050000", 50000),
    ("r00600000", 600000),
    ("r07000000", 7000000),
    ("r80000000", 80000000),
    ("r99999999", 99999999),
    ("r25664875", 25664875),
    ("r66874963", 66874963),
    ("r45777852", 45777852),
    ("r45", 0),
]


@pytest.mark.parametrize("index, expected", get_int_index_data)
def test_get_int_index(index, expected):
    assert Requirement.get_int_index(index) == expected
