"""Makes the expected results in expected/ with pandas (the tests compare qb-ml to them).

    python gen_expected.py

Needs pandas and numpy. data.csv and depts.csv are written by hand. iris.csv (scikit-learn's
iris data with the species named, header row added) is made here when scikit-learn is
installed; the copy in this folder is what the tests use, so they need neither.
"""

import os
import sys

import numpy as np
import pandas as pd

here = os.path.dirname(os.path.abspath(__file__))
out = os.path.join(here, "expected")
os.makedirs(out, exist_ok=True)


def save(df, name, index=False):
    df.to_csv(os.path.join(out, name), index=index, float_format="%.17g")


def write_iris():
    try:
        import sklearn
    except ImportError:
        return
    src = os.path.join(os.path.dirname(sklearn.__file__), "datasets", "data", "iris.csv")
    if not os.path.exists(src):
        return
    names = ["sepal_length", "sepal_width", "petal_length", "petal_width", "species"]
    d = pd.read_csv(src, skiprows=1, header=None, names=names)
    d["species"] = d["species"].map({0: "setosa", 1: "versicolor", 2: "virginica"})
    d.to_csv(os.path.join(here, "iris.csv"), index=False)


if "--iris" in sys.argv:
    write_iris()

pd.set_option("display.width", 1000)
pd.set_option("display.max_columns", None)

data = pd.read_csv(os.path.join(here, "data.csv"))
depts = pd.read_csv(os.path.join(here, "depts.csv"))
iris = pd.read_csv(os.path.join(here, "iris.csv"))

# what read_csv makes of the messy file (the note column has quotes, a comma and a line break)
save(data, "read.csv")

# describe
save(data.describe().reset_index(), "describe_data.csv")
save(iris.describe().reset_index(), "describe_iris.csv")

# groupby
g = data.groupby("dept").agg(
    age_mean=("age", "mean"),
    salary_sum=("salary", "sum"),
    salary_mean=("salary", "mean"),
    score_std=("score", "std"),
    age_count=("age", "count"),
    salary_median=("salary", "median"),
    age_min=("age", "min"),
    age_max=("age", "max"),
    city_nunique=("city", "nunique"),
    name_first=("name", "first"),
    note_first=("note", "first"),
    size=("id", "size"),
).reset_index()
save(g, "groupby_dept.csv")
g2 = data.groupby(["dept", "city"]).agg(salary_sum=("salary", "sum"), id_count=("id", "count")).reset_index()
save(g2, "groupby_two.csv")
num = ["sepal_length", "sepal_width", "petal_length", "petal_width"]
gi = iris.groupby("species").agg(**{f"{c}_{f}": (c, f) for c in num for f in ("mean", "std")}).reset_index()
save(gi, "groupby_iris.csv")

# sort (missing last, stable)
save(data.sort_values(["dept", "age"], ascending=[True, False], na_position="last", kind="stable"), "sort_multi.csv")
save(data.sort_values("age", kind="stable", na_position="last"), "sort_age.csv")
save(data.sort_values("salary", ascending=False, kind="stable", na_position="last"), "sort_salary_desc.csv")
save(data.sort_values("city", kind="stable", na_position="last"), "sort_city.csv")

# filter
save(data[(data.age > 30) & (data.city == "Bangkok")], "filter_a.csv")
save(data[~((data.dept == "HR") | data.salary.isna())], "filter_b.csv")
save(data[data.city.isin(["Bangkok", "Phuket"]) & (data.score >= 8)], "filter_c.csv")
save(data[data.age != 34], "filter_d.csv")
save(data[data.salary / 1000 > 50], "filter_e.csv")

# merge
left = data[["id", "name", "dept"]]
for how in ("inner", "left", "outer"):
    save(left.merge(depts, on="dept", how=how), f"merge_{how}.csv")

# get_dummies and label encoding
sub = data[["age", "dept", "city"]]
save(pd.get_dummies(sub, columns=["dept", "city"], dtype=float), "dummies.csv")
classes = np.unique(data.dept)
save(pd.DataFrame({"dept": np.searchsorted(classes, data.dept)}), "label_dept.csv")
with open(os.path.join(out, "label_dept_classes.txt"), "w") as f:
    f.write("\n".join(classes))

# fillna / dropna
save(data[["age", "salary", "score"]].fillna(data[["age", "salary", "score"]].mean()), "fill_mean.csv")
save(data[["age", "salary", "score"]].fillna(data[["age", "salary", "score"]].median()), "fill_median.csv")
c = data[["city", "dept"]]
save(c.fillna({"city": c.city.mode()[0]}), "fill_mode.csv")
save(data.dropna(subset=["age", "salary"]), "dropna_subset.csv")

# computed columns
comp = data[["id", "age", "salary", "score"]].copy()
comp["mix"] = (comp.age + comp.score) / 2
comp["bonus"] = comp.salary * 0.1 + 100
comp["rounded"] = (comp.salary / 7).round(2)
comp["power"] = -(comp.score**2) + comp.age % 5
comp["flag"] = ((comp.age > 30) & (comp.score < 8)).astype(float)
save(comp, "compute.csv")

# value counts and unique
vc = data.city.value_counts()
save(pd.DataFrame({"city": vc.index, "count": vc.values}), "value_counts_city.csv")
vd = data.dept.value_counts()
save(pd.DataFrame({"dept": vd.index, "count": vd.values}), "value_counts_dept.csv")
with open(os.path.join(out, "unique_city.txt"), "w") as f:
    f.write("\n".join(data.city.dropna().unique()))

# the printed table (pandas' repr)
pd.set_option("display.max_rows", 10)
with open(os.path.join(out, "table_iris_head.txt"), "w") as f:
    f.write(repr(iris.head(6)))
with open(os.path.join(out, "table_iris_long.txt"), "w") as f:
    f.write(repr(iris))
with open(os.path.join(out, "table_data.txt"), "w") as f:
    f.write(repr(data[["id", "age", "city", "salary", "score"]].head(8)))
print("done")
