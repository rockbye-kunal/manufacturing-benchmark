from mfgbench.jsp_checker import grade_jsp


def grade(answer, task, ref, state=None):
    return grade_jsp(answer, task, ref)
