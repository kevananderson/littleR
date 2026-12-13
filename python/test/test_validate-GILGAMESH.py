from context import littleR
from littleR.validate import Validator, FileNote, IndexNote
from littleR.requirement import Requirement

from context_requirement import *
from context_validate import *
from context_files import *


def test_validator_notes(reports_text):
    v = Validator()
    v.note("This is a note.")
    assert v.problem_count() == 0
    v.note("This is a problem.", problem=True)
    assert v.problem_count() == 1
    assert v.report() == reports_text["validator_notes"]


def test_validator_file_notes(customer_file, reports_text):
    v = Validator()
    v.file_note(customer_file, "This is a note.")
    assert v.problem_count() == 0
    v.file_note(customer_file, "This is a problem.", problem=True)
    assert v.problem_count() == 1
    assert v.report() == reports_text["validator_file_notes"]


def test_validator_index_note(software_file, requirement_data, reports_text):
    v = Validator()
    data = requirement_data["requirement"]
    req = Requirement.factory(software_file, data)
    v.index_note(req, "This is a note.")
    assert v.problem_count() == 0
    v.index_note(req, "This is a problem.", problem=True)
    assert v.problem_count() == 1
    print(f"[{v.report()}]")
    print(f"<{reports_text["validator_index_note"]}>")
    assert v.report() == reports_text["validator_index_note"]


def test_validator_problem_count():
    v = Validator()
    assert v.problem_count() == 0
    v.note("Problems = 0")
    for i in range(1, 11):
        v.note(f"Problems = {i}", problem=True)
        assert v.problem_count() == i


def test_validator_init(scratch_path):
    v = Validator().set_path(scratch_path)
    assert v.report() == "Validation Report\nProblems: 0"
    assert str(v) == "Validator"
    relative_path = os.path.relpath(v.path(), os.getcwd()).replace("\\", "/")
    assert relative_path == "test/scratch"
    assert v.report_path() == v.path() + "\\validation_report.txt"

    path = os.path.join(scratch_path, "create")
    v = Validator().set_path(path)
    relative_path = os.path.relpath(v.path(), os.getcwd()).replace("\\", "/")
    assert relative_path == "test/scratch/create"


def test_validator_negative():
    v = Validator()

    with pytest.raises(TypeError):
        v.set_path()
    with pytest.raises(TypeError):
        v.set_path(42)

    with pytest.raises(TypeError):
        v.write_report()
    with pytest.raises(ValueError):
        v.set_path("Invalid Path:?")
        v.write_report()

def test_validator_negative_note():
    v = Validator()

    with pytest.raises(TypeError):
        v.note()
    with pytest.raises(TypeError):
        v.note(42)
    with pytest.raises(TypeError):
        v.note((42, 42))
    with pytest.raises(TypeError):
        v.note({"note": "This is a note."})
    with pytest.raises(TypeError):
        v.note("", problem=42)
    with pytest.raises(TypeError):
        v.note("", problem=(42, 42))


def test_validator_negative_file_note(customer_file):
    v = Validator()

    with pytest.raises(TypeError):
        v.file_note()
    with pytest.raises(TypeError):
        v.file_note(42, "")
    with pytest.raises(TypeError):
        v.file_note("test/scratch/not_here", "42")
    with pytest.raises(TypeError):
        v.file_note({"note": "This is a note."})
    with pytest.raises(TypeError):
        v.file_note(customer_file, 42)
    with pytest.raises(TypeError):
        v.file_note(customer_file, (42, "42"))
    with pytest.raises(TypeError):
        v.file_note(customer_file, "", problem=42)
    with pytest.raises(TypeError):
        v.file_note(customer_file, "This is a problem.", problem=(42, 42))
    
    f = FileNote(customer_file)

    with pytest.raises(TypeError):
        f.note(42)
    with pytest.raises(TypeError):
        f.note()
    with pytest.raises(TypeError):
        f = FileNote(42)
    with pytest.raises(TypeError):
        f = FileNote("42")
    with pytest.raises(TypeError):
        f.add_index_note(42)
    with pytest.raises(TypeError):
        f.add_index_note("Index Note")



def test_validator_negative_index_note(software_file, requirement_data):
    v = Validator()
    data = requirement_data["requirement"]
    req = Requirement.factory(software_file, data)

    with pytest.raises(TypeError):
        v.index_note()
    with pytest.raises(TypeError):
        v.index_note(42, "")
    with pytest.raises(TypeError):
        v.index_note("req", "")
    with pytest.raises(TypeError):
        v.index_note(req, 42)
    with pytest.raises(TypeError):
        v.index_note(req, {"42": 42})
    with pytest.raises(TypeError):
        v.index_note(req, "", problem=42)
    with pytest.raises(TypeError):
        v.index_note(req, "This is a problem.", problem="True")
    with pytest.raises(TypeError):
        v.index_note(req, "This is a problem.", problem=42)

    i = IndexNote(req)

    with pytest.raises(TypeError):
        IndexNote()
    with pytest.raises(TypeError):
        IndexNote(42)
    with pytest.raises(TypeError):
        i.note(42)
    with pytest.raises(TypeError):
        i.note({"note": "This is a note."})
    with pytest.raises(TypeError):
        i.note()
